import { CreateWorkTrackerWorkItemDocument } from "../../../features/work-items/generated/workItems.documents";
import {
  compactWorktrackerId,
  publicWorktrackerId,
} from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import { readBoardRows } from "../board/boardQueries";
import { isRefusal } from "./refusalMessages";

export interface NewTicket {
  /** A ticket, or a module for one at its top. */
  readonly parentId: string;
  readonly typeId: string;
  readonly name: string;
  readonly description: string;
}

export interface TicketCreation {
  /** Answers with the new ticket's id. */
  create(projectId: string, ticket: NewTicket): Promise<string>;
}

const wordsOf = ({ parentId, typeId, name, description }: NewTicket) =>
  JSON.stringify([parentId, typeId, name, description]);

const samePublicId = (left: string | null, right: string) =>
  left !== null && publicWorktrackerId(left) === publicWorktrackerId(right);

/**
 * Creating a ticket takes no request id, so this keeps a retry from making a
 * second one. Saved again while the first try is under way, the same words
 * wait for its answer; after an answer that never came, they first look for a
 * ticket that was not there before and says the same thing.
 */
export function createTicketCreation(options: {
  reloadTickets: () => Promise<void>;
}): TicketCreation {
  /** Both by {@link wordsOf} the ticket: its sheet may be closed and opened between two tries. */
  const running = new Map<string, Promise<string>>();
  /** Tickets with no answer, and those that were there before them. */
  const unanswered = new Map<string, ReadonlySet<string>>();

  const rows = (projectId: string) => readBoardRows(projectId)?.tickets.tickets.nodes ?? [];

  async function save(projectId: string, ticket: NewTicket): Promise<string> {
    const words = wordsOf(ticket);
    const before = unanswered.get(words);
    if (before) {
      await options.reloadTickets();
      const saved = rows(projectId).find((row) =>
        !before.has(row.id) && row.name === ticket.name
        && samePublicId(row.issue_type_id, ticket.typeId)
        && samePublicId(row.parent_id, ticket.parentId));
      if (saved) {
        unanswered.delete(words);
        return publicWorktrackerId(saved.id);
      }
    }

    const known = new Set(rows(projectId).map((row) => row.id));
    try {
      // No state: the Mac puts a new ticket where its workflow starts.
      const { data } = await studioApolloClient().mutate({
        mutation: CreateWorkTrackerWorkItemDocument,
        variables: {
          projectId: compactWorktrackerId(projectId),
          name: ticket.name,
          description: ticket.description,
          issueTypeId: compactWorktrackerId(ticket.typeId),
          parentId: compactWorktrackerId(ticket.parentId),
        },
      });
      if (!data) throw new Error("The Mac answered without a ticket.");
      unanswered.delete(words);
      // The board lists it before the person is told it is there. The live
      // connection reads the list again if this read fails.
      await options.reloadTickets().catch(() => {});
      return publicWorktrackerId(data.create_work_item.id);
    } catch (error) {
      if (!isRefusal(error)) unanswered.set(words, before ?? known);
      throw error;
    }
  }

  return {
    create(projectId, ticket) {
      const words = wordsOf(ticket);
      const current = running.get(words);
      if (current) return current;
      const attempt = save(projectId, ticket).finally(() => running.delete(words));
      running.set(words, attempt);
      return attempt;
    },
  };
}
