import { WorkTrackerProjectOpenDocument } from "../../../features/projects/generated/projects.documents";
import { compactWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import { createTicketCreation } from "./ticketCreation";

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

/** The + button's idea: a new Story at the top of its module, once however often it is sent. */
export function createIdeaCapture(options: {
  projectId: () => string | null;
  reloadTickets: () => Promise<void>;
}): IdeaCapture {
  const tickets = createTicketCreation(options);
  return {
    async capture({ moduleId, name, description }) {
      const projectId = options.projectId();
      const types = projectId
        ? studioApolloClient().cache.readQuery({
            query: WorkTrackerProjectOpenDocument,
            variables: { projectId: compactWorktrackerId(projectId) },
          })?.issue_types.nodes
        : undefined;
      const story = types?.find((type) => type.level === "task" && type.name === "Story");
      if (!projectId || !story) throw new NoStoryTypeError();
      return tickets.create(projectId, { parentId: moduleId, typeId: story.id, name, description });
    },
  };
}
