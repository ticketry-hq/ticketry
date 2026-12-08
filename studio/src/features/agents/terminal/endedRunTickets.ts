import { studioApolloClient } from "../../../shared/apollo/client";
import { documentOperationName } from "../../../graphql-foundation/typedDocument";
import {
  InstantRunTicketsDocument,
  type InstantRunTicketsQuery,
  type InstantRunTicketsQueryVariables,
} from "./generated/instantRunTickets.documents";

/** The run an end returned: its status and when it ended. */
export interface EndedRun {
  readonly id: string;
  readonly status: string;
  readonly endedAt: string | null;
}

const instantRunTicketsOperationName = documentOperationName(InstantRunTicketsDocument);

/**
 * Writes a committed end into every cached ticket list that holds the run, so
 * its row reads ended from the authoritative result and not only after a
 * refetch. A ticket's end kind is its run's status once it has ended.
 */
export function writeEndedRunToTickets(run: EndedRun): void {
  if (!run.endedAt) return;
  const client = studioApolloClient();
  for (const holding of client.getObservableQueries("all")) {
    if (documentOperationName(holding.options.query) !== instantRunTicketsOperationName) continue;
    client.cache.updateQuery<InstantRunTicketsQuery, InstantRunTicketsQueryVariables>(
      {
        query: InstantRunTicketsDocument,
        variables: holding.variables as InstantRunTicketsQueryVariables,
      },
      (data) => {
        if (!data?.tickets.some((ticket) => ticket.agent_run_id === run.id)) return data;
        return {
          ...data,
          tickets: data.tickets.map((ticket) =>
            ticket.agent_run_id === run.id
              ? { ...ticket, ended_at: run.endedAt, end_kind: run.status }
              : ticket
          ),
        };
      },
    );
  }
}
