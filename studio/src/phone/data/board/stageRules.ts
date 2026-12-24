import type { ScopedWorkflowSettings } from "../../../shared/api/types";
import { isResolved } from "../../../shared/utilities/display";
import type { PhoneBoard, PhoneModule, PhoneTicket } from "../phoneData";
import { PHONE_AGENTS, type PhoneAgent, type PhoneCatalog } from "./phoneCatalog";

type StageBinding = ScopedWorkflowSettings["launch_bindings"][number];

/** What starts an agent on this ticket type in this state, or null when nothing can. */
export function stageBinding(
  catalog: PhoneCatalog,
  ticket: PhoneTicket,
  stateId: string,
): StageBinding | null {
  const binding = catalog.workflowByType.get(ticket.typeId)?.launch_bindings
    .find((candidate) => candidate.state_id === stateId);
  // The Mac refuses to start an agent with nothing to tell it.
  return binding?.prompt.trim() ? binding : null;
}

/** The stage's own agent when it is turned on, else the first that is. */
export function suggestedAgent(
  catalog: PhoneCatalog,
  configured: string | null | undefined,
): PhoneAgent {
  const wanted = configured ?? catalog.defaultAgent;
  return catalog.agents.find((agent) => agent === wanted) ?? catalog.agents[0] ?? PHONE_AGENTS[0];
}

export function moduleOf(board: PhoneBoard, ticket: PhoneTicket): PhoneModule | undefined {
  return ticket.moduleId ? board.moduleById.get(ticket.moduleId) : undefined;
}

export function hasLiveRun(board: PhoneBoard, ticket: PhoneTicket): boolean {
  const run = board.runByTicket.get(ticket.id);
  return run !== undefined && run.label !== "failed";
}

/**
 * The Mac's own rule for "nothing waits for this any more": finished, or in
 * Review. A ticket that is not on the board is archived, which counts too.
 */
export function isSatisfied(board: PhoneBoard, ticketId: string): boolean {
  const ticket = board.ticketById.get(ticketId);
  if (!ticket) return true;
  const state = board.stateById.get(ticket.stateId);
  return isResolved(state) || state?.name === "Review";
}
