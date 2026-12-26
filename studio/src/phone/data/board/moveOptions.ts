import {
  offTrackStates,
  permittedStateIds,
  workflowTrack,
} from "../../../features/workflows/selectors/workflowMoves";
import type { State } from "../../../shared/api/types";
import { isResolved } from "../../../shared/utilities/display";
import type { Arrival, MoveOption, PhoneBoard, PhoneTicket } from "../phoneData";
import { phoneState, type PhoneCatalog } from "./phoneCatalog";
import { hasLiveRun, moduleOf, stageBinding, suggestedAgent } from "./stageRules";

/**
 * What happens to agents when this ticket arrives in this state. A start there
 * happens also while an agent is on the ticket: the workflow's edge says
 * whether that one takes the next step or is ended for a new one.
 */
function arrival(
  board: PhoneBoard,
  catalog: PhoneCatalog,
  ticket: PhoneTicket,
  state: State & { id: string },
): Arrival | null {
  const shown = board.runByTicket.get(ticket.id);
  if (isResolved(state)) {
    return shown && hasLiveRun(board, ticket) && !shown.otherMac
      ? { how: "stop", agent: shown.agent, otherMac: null }
      : null;
  }
  const binding = stageBinding(catalog, ticket, state.id);
  if (!binding?.auto_start || !moduleOf(board, ticket)?.folderLinked) return null;
  const agent = suggestedAgent(catalog, binding.agent);
  const incumbent = shown?.workflowRun;
  if (!incumbent) return { how: "new", agent, otherMac: null };
  const { otherMac } = incumbent;
  const edge = catalog.workflowByType.get(ticket.typeId)?.transitions.find(
    ({ from_state_id, to_state_id }) =>
      from_state_id === ticket.stateId && to_state_id === state.id,
  );
  if (edge?.handoff) return { how: "continue", agent: incumbent.agent, otherMac };
  return incumbent.label === "failed"
    ? { how: "new", agent, otherMac: null }
    : { how: "replace", agent, otherMac };
}

/** Where a ticket can go: the state it is in first, then its workflow in order. */
export function moveOptions(
  board: PhoneBoard,
  catalog: PhoneCatalog,
  ticketId: string,
): readonly MoveOption[] {
  const ticket = board.ticketById.get(ticketId);
  if (!ticket) return [];
  const workflow = catalog.workflowByType.get(ticket.typeId);
  const permitted = permittedStateIds(workflow, ticket.stateId);
  const track = workflowTrack(catalog.states, workflow);
  const current = board.stateById.get(ticket.stateId);
  const others = [...track, ...offTrackStates(catalog.states, track, permitted)]
    .filter((state) => state.id !== ticket.stateId)
    .map((state): MoveOption => {
      const allowed = permitted.has(state.id);
      return {
        state: phoneState(state),
        current: false,
        blocked: allowed
          ? null
          : current
            ? `Cannot move here from ${current.name}.`
            : "Give it a state in Ticketry on the Mac first.",
        arrival: allowed ? arrival(board, catalog, ticket, state) : null,
      };
    });
  return current
    ? [{ state: current, current: true, blocked: null, arrival: null }, ...others]
    : others;
}
