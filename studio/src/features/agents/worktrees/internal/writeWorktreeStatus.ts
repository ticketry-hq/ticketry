import type { ApolloClient } from "@apollo/client";
import { WorktreeStatusDocument, type WorktreeStatusQuery } from "../generated/worktreeStatus.documents";
import type { WorktreeStatus } from "./types";

export function writeWorktreeStatus(client: ApolloClient, taskId: string, status: WorktreeStatus): void {
  client.writeQuery({
    query: WorktreeStatusDocument,
    variables: { taskId },
    data: {
      worktree_status: {
        __typename: "WorktreeStatusView",
        ...status,
        adopted_from_t3: status.adopted_from_t3 === true,
      },
    } as WorktreeStatusQuery,
  });
}
