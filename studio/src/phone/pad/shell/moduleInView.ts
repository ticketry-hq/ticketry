import type { PhoneBoard } from "../../data/phoneData";
import { moduleInTrail, placeBeforeNow, type NavigationState, type Place } from "../../navigation/navigationStack";
import { openModules, type PadRecord } from "../../navigation/padRecord";

/** The module a place belongs to, or null when it is gone or belongs to none. */
export function placeModuleId(board: PhoneBoard, place: Place): string | null {
  switch (place.screen) {
    case "home":
    case "changes": return place.moduleId;
    case "ticket":
    case "agent": return board.ticketById.get(place.ticketId)?.moduleId ?? null;
    case "conversation": return board.conversationById.get(place.runId)?.moduleId ?? null;
    default: return null;
  }
}

/** False once what the place shows has left the board. */
export function placeExists(board: PhoneBoard, place: Place): boolean {
  switch (place.screen) {
    case "ticket":
    case "agent": return board.ticketById.has(place.ticketId);
    case "conversation": return board.conversationById.has(place.runId);
    case "changes":
      return board.moduleById.has(place.moduleId) && (!place.ticketId || board.ticketById.has(place.ticketId));
    default: return true;
  }
}

/**
 * The module the left column lists. The narrow layout can arrive without one,
 * from All: then the module of what is open there, else the one used last.
 */
export function moduleInView(board: PhoneBoard, record: PadRecord, state: NavigationState): string | null {
  const known = (id: string | null) => (id && board.moduleById.has(id) ? id : null);
  const open = openModules(board, record);
  const isOpen = (id: string | null) => !!id && open.some((module) => module.id === id);
  const inTrail = known(moduleInTrail(state));
  if (inTrail) return inTrail;
  const own = known(placeModuleId(board, placeBeforeNow(state) ?? state.place));
  if (isOpen(own)) return own;
  return isOpen(record.lastModule) ? record.lastModule : open[0]?.id ?? null;
}
