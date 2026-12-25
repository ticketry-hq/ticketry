import type { PhoneBoard } from "../../data/phoneData";
import { placeBeforeNow, type NavigationState, type Place } from "../../navigation/navigationStack";
import { BackIcon } from "../../parts/icons";
import { usePhoneShell } from "../../parts/phoneShellContext";
import { usePadShell } from "./padShellContext";

/** What a way back is called. */
export function placeName(board: PhoneBoard, place: Place): string {
  switch (place.screen) {
    case "ticket":
    case "agent": return board.ticketById.get(place.ticketId)?.name ?? "the ticket";
    case "conversation": return board.conversationById.get(place.runId)?.title ?? "the conversation";
    case "changes": return "Changes";
    case "now": return "Now";
    case "search": return "Search";
    case "home": return (place.moduleId && board.moduleById.get(place.moduleId)?.name) || "all modules";
  }
}

/**
 * The way back out of Now, or from a link inside the work area. Choosing a row
 * in the left column is no step away from it, so there is nothing to show then.
 */
export function BackBar({ state }: { state: NavigationState }) {
  const { board, back } = usePhoneShell();
  const { toggleNow } = usePadShell();
  const beforeNow = placeBeforeNow(state);
  const firstStep = state.nowFrom === undefined ? 1 : state.nowFrom + 1;
  const previous = state.trail.length > firstStep ? state.trail.at(-1)! : null;
  if (!previous && !beforeNow) return null;
  const to = previous ?? beforeNow!;
  return (
    <button type="button" className="back-bar" onClick={previous ? back : toggleNow}>
      <BackIcon />
      <span>Back to {placeName(board, to)}</span>
    </button>
  );
}
