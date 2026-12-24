import { WorkTrackerProjectOpenDocument } from "../../../features/projects/generated/projects.documents";
import { CreateWorkTrackerWorkItemDocument } from "../../../features/work-items/generated/workItems.documents";
import {
  compactWorktrackerId,
  publicWorktrackerId,
} from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import { readBoardRows } from "../board/boardQueries";
import { isRefusal } from "./refusalMessages";

export interface Idea {
  readonly moduleId: string;
  readonly name: string;
  readonly description: string;
}

export interface IdeaCapture {
  /** Saves the idea as a Story in its module and answers with the ticket's id. */
  capture(idea: Idea): Promise<string>;
}

export class NoStoryTypeError extends Error {}

const wordsOf = ({ moduleId, name, description }: Idea) =>
  JSON.stringify([moduleId, name, description]);

type TicketRow = NonNullable<ReturnType<typeof readBoardRows>>["tickets"]["tickets"]["nodes"][number];

/**
 * Creating a ticket takes no request id, so this keeps a retry from making a
 * second one. Saved again while the first try is under way, the same words
 * wait for its answer; after an answer that never came, they first look for a
 * ticket that was not there before and says the same thing.
 */
export function createIdeaCapture(options: {
  projectId: () => string | null;
  reloadTickets: () => Promise<void>;
}): IdeaCapture {
  /** Both by {@link wordsOf} the idea: the sheet may be closed and opened between two tries. */
  const running = new Map<string, Promise<string>>();
  /** Ideas with no answer, and the tickets that were there before them. */
  const unanswered = new Map<string, ReadonlySet<string>>();

  const rows = (projectId: string): readonly TicketRow[] =>
    readBoardRows(projectId)?.tickets.tickets.nodes ?? [];

  async function save(idea: Idea): Promise<string> {
    const projectId = options.projectId();
    const types = projectId
      ? studioApolloClient().cache.readQuery({
          query: WorkTrackerProjectOpenDocument,
          variables: { projectId: compactWorktrackerId(projectId) },
        })?.issue_types.nodes
      : undefined;
    const story = types?.find((type) => type.level === "task" && type.name === "Story");
    if (!projectId || !story) throw new NoStoryTypeError();

    const words = wordsOf(idea);
    const before = unanswered.get(words);
    if (before) {
      await options.reloadTickets();
      const saved = rows(projectId).find((row) =>
        !before.has(row.id) && row.name === idea.name && row.issue_type_id === story.id
        && row.module_id !== null
        && publicWorktrackerId(row.module_id) === publicWorktrackerId(idea.moduleId));
      if (saved) {
        unanswered.delete(words);
        return publicWorktrackerId(saved.id);
      }
    }

    const known = new Set(rows(projectId).map((row) => row.id));
    try {
      // No state: the Mac puts a new Story where its workflow starts, Ideas.
      const { data } = await studioApolloClient().mutate({
        mutation: CreateWorkTrackerWorkItemDocument,
        variables: {
          projectId: compactWorktrackerId(projectId),
          name: idea.name,
          description: idea.description,
          issueTypeId: compactWorktrackerId(story.id),
          parentId: compactWorktrackerId(idea.moduleId),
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
    capture(idea) {
      const words = wordsOf(idea);
      const current = running.get(words);
      if (current) return current;
      const attempt = save(idea).finally(() => running.delete(words));
      running.set(words, attempt);
      return attempt;
    },
  };
}
