import { useQuery } from "@apollo/client/react";
import { useMemo } from "react";
import { studioApolloClient } from "../../../shared/apollo/client";
import { documentOperationName } from "../../../graphql-foundation/typedDocument";
import {
  InstantRunTicketsDocument,
  type InstantRunTicketsQuery,
} from "./generated/instantRunTickets.documents";

export interface InstantRunTicket {
  agentRunId: string;
  title: string;
  startedAt: string;
  /** `terminal` or `t3_thread` (a chat run). */
  host: string;
  t3ThreadId: string | null;
  /** Set only on an ended chat run; live rows have none. */
  endedAt: string | null;
  /** How an ended chat run ended: exited, lost, terminated or failed. */
  endKind: string | null;
  /** A turn started on the chat host after the run ended. */
  outsideActivityAt: string | null;
}

type TicketRow = InstantRunTicketsQuery["tickets"][number];

const EMPTY_TICKETS: InstantRunTicket[] = [];

function presentTicket(ticket: TicketRow): InstantRunTicket {
  return {
    agentRunId: ticket.agent_run_id,
    title: ticket.title,
    startedAt: ticket.started_at,
    host: ticket.host ?? "terminal",
    t3ThreadId: ticket.t3_thread_id ?? null,
    endedAt: ticket.ended_at ?? null,
    endKind: ticket.end_kind ?? null,
    outsideActivityAt: ticket.outside_activity_at ?? null,
  };
}

/**
 * Taskless Instant conversations, projected as safe ticket rows: every live
 * one, then the most recently ended chat runs.
 */
export function useInstantRunTickets(
  projectId: string | null,
  moduleId: string | null,
): InstantRunTicket[] {
  const query = useQuery(InstantRunTicketsDocument, {
    client: studioApolloClient(),
    variables: {
      projectId: projectId ?? "",
      moduleId: moduleId ?? "",
    },
    skip: !projectId || !moduleId,
  });
  const tickets = query.data?.tickets;
  return useMemo(
    () => (tickets ? tickets.map(presentTicket) : EMPTY_TICKETS),
    [tickets],
  );
}

const ticketsOperationName = documentOperationName(InstantRunTicketsDocument);

/**
 * The ticket row for one run from the module lists this page holds, or null
 * when none lists it. Apollo owns the rows; this only reads them.
 */
export function instantRunTicketFor(runId: string): InstantRunTicket | null {
  for (const observable of studioApolloClient().getObservableQueries("active")) {
    if (documentOperationName(observable.options.query) !== ticketsOperationName) continue;
    const data = observable.getCurrentResult().data as InstantRunTicketsQuery | undefined;
    const row = data?.tickets?.find((ticket) => ticket.agent_run_id === runId);
    if (row) return presentTicket(row);
  }
  return null;
}
