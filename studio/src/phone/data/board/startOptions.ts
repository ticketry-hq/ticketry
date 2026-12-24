import {
  isRunNowEligible,
  RUN_NOW_TARGET_STATE,
} from "../../../features/work-items/runNowEligibility";
import { modelDisplayName } from "../../../features/agent-start/modelNames";
import { resolveSavedLaunch, savedForStage } from "../../../features/settings/launch-choices/launchChoices";
import { isResolved } from "../../../shared/utilities/display";
import type { PhoneBoard, PhoneTicket, StartOptions } from "../phoneData";
import { PHONE_AGENTS, type PhoneCatalog } from "./phoneCatalog";
import { hasLiveRun, isSatisfied, moduleOf, stageBinding, suggestedAgent } from "./stageRules";

function whyBlocked(
  board: PhoneBoard,
  catalog: PhoneCatalog,
  ticket: PhoneTicket,
  canStartHere: boolean,
): string | null {
  const state = board.stateById.get(ticket.stateId);
  const module = moduleOf(board, ticket);
  if (isResolved(state)) return `This ticket is ${state?.name}. Move it back first to start an agent.`;
  if (!module) return "This ticket is not in a module, so an agent has no folder to work in.";
  if (!module.folderLinked) {
    return `${module.name} has no folder on your Mac. Link one in Ticketry on the Mac.`;
  }
  if (hasLiveRun(board, ticket)) {
    const otherMac = board.runByTicket.get(ticket.id)?.otherMac;
    return otherMac
      ? `An agent is already on this ticket, on ${otherMac}.`
      : "An agent is already on this ticket.";
  }
  if (catalog.agents.length === 0) {
    return "No agent is turned on. Turn on Claude or Codex in Ticketry on the Mac.";
  }
  if (!canStartHere) {
    return `No agent is set up for ${state?.name ?? "this state"}. Move the ticket first, or set one up in Ticketry on the Mac.`;
  }
  return null;
}

const NOT_ON_THE_BOARD: StartOptions = {
  blocked: "This ticket is no longer on the board.",
  waitingFor: [],
  agents: [],
  suggestedAgent: PHONE_AGENTS[0],
  savedModel: null,
  buildNow: null,
  group: null,
};

/** The ticket, then its parents, closest first. */
function lineageOf(board: PhoneBoard, ticket: PhoneTicket): string[] {
  const ids: string[] = [];
  for (let at: PhoneTicket | undefined = ticket; at && !ids.includes(at.id);
    at = at.parentId ? board.ticketById.get(at.parentId) : undefined) ids.push(at.id);
  return ids;
}

/** How an agent can start on this ticket, or why none can. */
export function startOptions(
  board: PhoneBoard,
  catalog: PhoneCatalog,
  ticketId: string,
): StartOptions {
  const ticket = board.ticketById.get(ticketId);
  if (!ticket) return NOT_ON_THE_BOARD;
  const binding = stageBinding(catalog, ticket, ticket.stateId);
  const saved = resolveSavedLaunch(
    catalog.launchChoices,
    lineageOf(board, ticket),
    savedForStage(catalog.launchChoices, ticket.typeId, ticket.stateId),
  ).choice;
  const children = board.childrenOf.get(ticket.id) ?? [];
  const openChildren = children.filter((child) => !isSatisfied(board, child.id)).length;
  const canBuildNow = isRunNowEligible(
    { issue_type: ticket.typeId, has_children: children.length > 0, state: ticket.stateId },
    catalog.states,
    catalog.types,
    catalog.workflowByType.get(ticket.typeId)?.transitions,
  );
  return {
    blocked: whyBlocked(board, catalog, ticket, binding !== null || canBuildNow),
    waitingFor: ticket.blockedBy
      .filter((id) => !isSatisfied(board, id))
      .flatMap((id) => board.ticketById.get(id) ?? []),
    agents: catalog.agents,
    suggestedAgent: suggestedAgent(catalog, saved?.provider ?? binding?.agent),
    savedModel: saved ? modelDisplayName(saved.model) : null,
    buildNow: canBuildNow ? { targetState: RUN_NOW_TARGET_STATE } : null,
    group: binding?.subtree_run_enabled && openChildren > 0 ? { count: openChildren } : null,
  };
}
