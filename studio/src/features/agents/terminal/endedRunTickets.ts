import { studioApolloClient } from "../../../shared/apollo/client";
import { documentOperationName } from "../../../graphql-foundation/typedDocument";
import {
  InstantRunTicketsDocument,
  type InstantRunTicketsQuery,
  type InstantRunTicketsQueryVariables,
} from "./generated/instantRunTickets.documents";

/** The run an end, close or reopen returned. */
export interface EndedRun {
  readonly id: string;
  readonly status: string;
  readonly endedAt: string | null;
  /** A close time hides the row; a returned null brings it back. */
  readonly closedAt?: string | null;
  readonly closedBy?: string | null;
}

const instantRunTicketsOperationName = documentOperationName(InstantRunTicketsDocument);

/**
 * Writes a committed end, close or reopen into every cached ticket list that holds
 * the run, so its row reads ended (or leaves the rows, when closed) from the
 * authoritative result and not only after a refetch. A ticket's end kind is
 * its run's status once it has ended. A closed row stays cached, flagged, so
 * "N ended today" keeps counting it.
 *
 * The write goes through the client, which tells the watching lists at once:
 * a plain cache write only schedules that notice, and the re-read the caller
 * starts next would hold it back until it answers (or for good, if it fails).
 */
export function writeEndedRunToTickets(run: EndedRun): void {
  if (!run.endedAt) return;
  const client = studioApolloClient();
  for (const holding of client.getObservableQueries("all")) {
    if (documentOperationName(holding.options.query) !== instantRunTicketsOperationName) continue;
    const variables = holding.variables as InstantRunTicketsQueryVariables;
    const data = client.cache.readQuery<InstantRunTicketsQuery, InstantRunTicketsQueryVariables>({
      query: InstantRunTicketsDocument,
      variables,
    });
    if (!data?.tickets.some((ticket) => ticket.agent_run_id === run.id)) continue;
    client.writeQuery<InstantRunTicketsQuery, InstantRunTicketsQueryVariables>({
      query: InstantRunTicketsDocument,
      variables,
      data: {
        ...data,
        tickets: data.tickets.map((ticket) =>
          ticket.agent_run_id === run.id
            ? {
              ...ticket,
              ended_at: run.endedAt,
              end_kind: run.status,
              ...(run.closedAt !== undefined ? { closed_at: run.closedAt } : {}),
              ...(run.closedBy !== undefined ? { closed_by: run.closedBy } : {}),
            }
            : ticket
        ),
      },
    });
  }
}
