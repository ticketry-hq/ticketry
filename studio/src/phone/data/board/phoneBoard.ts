import { compareWorkItemOrder } from "../../../features/work-items/issueAdapter";
import { publicWorktrackerId } from "../../../shared/api/generatedWorktracker";
import type { PhoneTicketFieldsFragment } from "../generated/phoneTickets.documents";
import type { PhoneBoard, PhoneConversation, PhoneRun, PhoneTicket } from "../phoneData";
import type { PhoneCatalog } from "./phoneCatalog";

/** The board before any run is on it: rebuilt only when tickets or settings change. */
export type BoardWithoutRuns = Omit<PhoneBoard, "runByTicket" | "conversations" | "conversationById">;

function phoneTicket(row: PhoneTicketFieldsFragment, projectKey: string): PhoneTicket {
  const moduleId = row.module_id ? publicWorktrackerId(row.module_id) : null;
  const parentId = row.parent_id ? publicWorktrackerId(row.parent_id) : null;
  return {
    id: publicWorktrackerId(row.id),
    key: `${projectKey}-${row.sequence_id}`,
    name: row.name,
    stateId: row.state_id ? publicWorktrackerId(row.state_id) : "",
    typeId: publicWorktrackerId(row.issue_type_id),
    moduleId,
    // A top-level ticket's parent is its module.
    parentId: parentId === moduleId ? null : parentId,
    blockedBy: row.blocked_by_edges.nodes.map((edge) => publicWorktrackerId(edge.to_issue_id)),
  };
}

export function boardWithoutRuns(
  rows: readonly PhoneTicketFieldsFragment[],
  catalog: PhoneCatalog,
): BoardWithoutRuns {
  const tickets = rows
    // One archived since the list was read is still in it.
    .filter((row) => !row.is_archived)
    .sort(compareWorkItemOrder)
    .map((row) => phoneTicket(row, catalog.projectKey));
  const childrenOf = new Map<string, PhoneTicket[]>();
  for (const ticket of tickets) {
    if (!ticket.parentId) continue;
    const siblings = childrenOf.get(ticket.parentId);
    if (siblings) siblings.push(ticket);
    else childrenOf.set(ticket.parentId, [ticket]);
  }
  return {
    projectName: catalog.projectName,
    modules: catalog.modules,
    allModules: catalog.allModules,
    states: catalog.phoneStates,
    tickets,
    ticketById: new Map(tickets.map((ticket) => [ticket.id, ticket])),
    childrenOf,
    stateById: new Map(catalog.phoneStates.map((state) => [state.id, state])),
    moduleById: catalog.moduleById,
  };
}

/** The board with the runs of tickets that are on it, and the conversations. */
export function boardWithRuns(
  board: BoardWithoutRuns,
  runs: ReadonlyMap<string, PhoneRun>,
  conversations: readonly PhoneConversation[] = [],
): PhoneBoard {
  return {
    ...board,
    runByTicket: new Map([...runs].filter(([ticketId]) => board.ticketById.has(ticketId))),
    conversations,
    conversationById: new Map(conversations.map((one) => [one.id, one])),
  };
}
