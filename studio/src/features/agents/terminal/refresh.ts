import type { ObservableQuery } from "@apollo/client";

import { studioApolloClient } from "../../../shared/apollo/client";
import { refreshDeclaredReads } from "../../../shared/apollo/declaredMutation/postWriteRefresh";
import { documentOperationName } from "../../../graphql-foundation/typedDocument";
import {
  ScratchResumableTerminalSessionsDocument,
  TaskResumableTerminalSessionsDocument,
} from "./generated/terminalSessions.documents";
import { InstantRunTicketsDocument } from "./generated/instantRunTickets.documents";
import { TaskChatRunsDocument } from "./generated/taskChatRuns.documents";
import { WorkItemEndedRunsDocument } from "./generated/workItemRunRestoration.documents";

const instantRunTicketsOperationName = documentOperationName(
  InstantRunTicketsDocument,
);
const taskResumableOperationName = documentOperationName(
  TaskResumableTerminalSessionsDocument,
);
const scratchResumableOperationName = documentOperationName(
  ScratchResumableTerminalSessionsDocument,
);
const endedRunsOperationName = documentOperationName(WorkItemEndedRunsDocument);
const taskChatRunsOperationName = documentOperationName(TaskChatRunsDocument);

function hasText(value: unknown): value is string {
  return typeof value === "string" && value.length > 0;
}

/** Every mounted resumable-session and ticket-list holding with usable variables. */
function terminalHoldings(): ObservableQuery[] {
  const client = studioApolloClient();
  return [...client.getObservableQueries("all")].filter(
    (observableQuery) => {
      const operationName = documentOperationName(observableQuery.options.query);
      const variables = observableQuery.variables as Record<string, unknown>;
      if (operationName === taskResumableOperationName) {
        return hasText(variables.taskId);
      }
      // A run that exits while its tab is open leaves the live holding on the
      // next live-only snapshot; only this read still carries it, so it has to
      // settle with the rest or the exited chip vanishes until a reload.
      if (operationName === endedRunsOperationName || operationName === taskChatRunsOperationName) {
        return hasText(variables.issueId);
      }
      if (
        operationName === scratchResumableOperationName ||
        operationName === instantRunTicketsOperationName
      ) {
        return hasText(variables.projectId) && hasText(variables.moduleId);
      }
      return false;
    },
  );
}

/** Refetch every mounted resumable-session holding from its original variables. */
export async function refreshTerminalHoldings(): Promise<void> {
  await Promise.all(terminalHoldings().map((holding) => holding.refetch()));
}

/**
 * Re-reads every mounted holding after a committed write, as a declared
 * mutation's refresh does: each read supersedes any read of the same list
 * that started before it, so a read that began before the write and lands
 * after it is answered from the cache instead of bringing back what the
 * write removed (a closed chat's row, for one).
 */
export async function refreshTerminalHoldingsAfterWrite(): Promise<void> {
  await refreshDeclaredReads(
    studioApolloClient(),
    terminalHoldings().map((holding) => ({
      query: holding.options.query,
      variables: holding.variables,
    })),
  );
}
