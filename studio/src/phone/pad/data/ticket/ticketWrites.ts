import {
  DeleteWorkTrackerWorkItemDocument,
  ReorderWorkTrackerWorkItemDocument,
  ReparentWorkTrackerWorkItemDocument,
  SetWorkTrackerBlockersDocument,
  TransitionWorkTrackerWorkItemDocument,
  UpdateWorkTrackerWorkItemDetailsDocument,
} from "../../../../features/work-items/generated/workItems.documents";
import { WorkTrackerProjectOpenDocument } from "../../../../features/projects/generated/projects.documents";
import { compactWorktrackerId } from "../../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { readBoardRows } from "../../../data/board/boardQueries";
import { createTicketCreation } from "../../../data/actions/ticketCreation";
import { createWhenLive, done, refused } from "../../../data/actions/whenLive";
import { usePhoneSession } from "../../../data/phoneSession";
import { describeTicket, readTicketNow } from "./describeTicket";
import { resumeRun } from "./resumeRun";
import type { TicketData } from "./ticketData";
import { deleteMessage, editMessage, parentMessage, resumeMessage } from "./ticketWriteMessages";

type TicketWrites = Pick<TicketData,
  | "rename" | "describe" | "setType" | "setParent" | "reorder" | "addBlocker" | "removeBlocker"
  | "addSubTicket" | "remove" | "cancelFinding" | "resume">;

const projectNow = () => usePhoneSession.getState().projectId;

/** Where the Mac puts what is cancelled, or null when the project has no such state. */
function cancelledStateId(): string | null {
  const projectId = projectNow();
  const open = projectId && studioApolloClient().readQuery({
    query: WorkTrackerProjectOpenDocument,
    variables: { projectId: compactWorktrackerId(projectId) },
  });
  return open ? open.states.nodes.find(({ group }) => group === "cancelled")?.id ?? null : null;
}

function moduleIdOf(ticketId: string): string | null {
  const projectId = projectNow();
  const rows = projectId ? readBoardRows(projectId)?.tickets.tickets.nodes : undefined;
  return rows?.find(({ id }) => id === compactWorktrackerId(ticketId))?.module_id ?? null;
}

/**
 * Every change the iPad makes to a ticket, on the operations the Mac's own
 * screens use. The Mac answers with the changed ticket, which the board then
 * shows; the list is read again where others can change with it.
 */
export function createTicketWrites({ reloadTickets }: {
  reloadTickets: () => Promise<void>;
}): TicketWrites {
  const whenLive = createWhenLive(() => usePhoneSession.getState().connection);
  const creation = createTicketCreation({ reloadTickets });
  // The change stands when this read fails; the live connection reads the list again.
  const showChanged = () => reloadTickets().catch(() => {});

  /** The set is replaced as a whole, so it starts from what the Mac has now. */
  const changeBlockers = (ticketId: string, change: (blockers: string[]) => string[]) =>
    whenLive(async () => {
      const now = await readTicketNow(ticketId);
      if (!now) return refused("This ticket is no longer on your Mac.");
      await studioApolloClient().mutate({
        mutation: SetWorkTrackerBlockersDocument,
        variables: {
          id: compactWorktrackerId(ticketId),
          blockedByIds: change(now.blocked_by_edges.nodes
            .map((edge) => compactWorktrackerId(edge.to_issue_id))),
        },
      });
      return done;
    }, editMessage);

  return {
    describe: (input) => describeTicket(whenLive, input),

    rename: ({ ticketId, name }) => whenLive(async () => {
      await studioApolloClient().mutate({
        mutation: UpdateWorkTrackerWorkItemDetailsDocument,
        variables: { id: compactWorktrackerId(ticketId), name },
      });
      return done;
    }, editMessage),

    setType: ({ ticketId, typeId }) => whenLive(async () => {
      await studioApolloClient().mutate({
        mutation: UpdateWorkTrackerWorkItemDetailsDocument,
        variables: { id: compactWorktrackerId(ticketId), issueTypeId: compactWorktrackerId(typeId) },
      });
      return done;
    }, editMessage),

    setParent: ({ ticketId, parentId }) => whenLive(async () => {
      await studioApolloClient().mutate({
        mutation: ReparentWorkTrackerWorkItemDocument,
        variables: { id: compactWorktrackerId(ticketId), parentId: compactWorktrackerId(parentId) },
      });
      await showChanged();
      return done;
    }, parentMessage),

    reorder: ({ ticketId, place: { beforeId, afterId } }) => whenLive(async () => {
      await studioApolloClient().mutate({
        mutation: ReorderWorkTrackerWorkItemDocument,
        variables: {
          id: compactWorktrackerId(ticketId),
          beforeId: beforeId && compactWorktrackerId(beforeId),
          afterId: afterId && compactWorktrackerId(afterId),
        },
      });
      await showChanged();
      return done;
    }, editMessage),

    addBlocker: ({ ticketId, blockerId }) => changeBlockers(ticketId, (blockers) =>
      [...new Set([...blockers, compactWorktrackerId(blockerId)])]),
    removeBlocker: ({ ticketId, blockerId }) => changeBlockers(ticketId, (blockers) =>
      blockers.filter((id) => id !== compactWorktrackerId(blockerId))),

    addSubTicket: ({ parentId, typeId, name }) => whenLive(async () => {
      const projectId = projectNow();
      if (!projectId) return refused("The board is still loading.");
      const ticketId = await creation.create(projectId, { parentId, typeId, name, description: "" });
      return { ok: true, value: { ticketId } };
    }, editMessage),

    remove: ({ ticketId }) => whenLive(async () => {
      await studioApolloClient().mutate({
        mutation: DeleteWorkTrackerWorkItemDocument,
        variables: { id: compactWorktrackerId(ticketId) },
      });
      await showChanged();
      return done;
    }, deleteMessage),

    cancelFinding: ({ findingId }) => whenLive(async () => {
      const targetStateId = cancelledStateId();
      if (!targetStateId) return refused("This project has no Cancelled state. Add one in Ticketry on the Mac.");
      await studioApolloClient().mutate({
        mutation: TransitionWorkTrackerWorkItemDocument,
        variables: { id: compactWorktrackerId(findingId), targetStateId },
      });
      await showChanged();
      return done;
    }),

    resume: ({ requestId, ticketId, runId }) => whenLive(async () => {
      const projectId = projectNow();
      const moduleId = moduleIdOf(ticketId);
      if (!projectId || !moduleId) return refused("This ticket is not in a module.");
      return resumeRun({ requestId, projectId, moduleId, ticketId, runId });
    }, resumeMessage),
  };
}
