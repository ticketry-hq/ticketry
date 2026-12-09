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
  /**
   * A person closed this chat. Closed rows are read only to count them in
   * "N ended today"; rows, tabs and restoration never see them.
   */
  closedAt: string | null;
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
    closedAt: ticket.closed_at ?? null,
  };
}

function isOpen(ticket: TicketRow): boolean {
  return !ticket.closed_at;
}

/**
 * Taskless Instant conversations, projected as safe ticket rows: every live
 * one, then the most recently ended chat runs. Closed chats are left out.
 */
export function useInstantRunTickets(
  projectId: string | null,
  moduleId: string | null,
): InstantRunTicket[] {
  return useInstantRunTicketsRead(projectId, moduleId).tickets;
}

/**
 * The same rows, with whether the module's read has answered: an empty list
 * before it does means "not known yet", after it means "none".
 */
export function useInstantRunTicketsRead(
  projectId: string | null,
  moduleId: string | null,
): { tickets: InstantRunTicket[]; resolved: boolean } {
  return useTicketRows(projectId, moduleId, false);
}

/**
 * Every row the module's read returned, closed chats included. Only for
 * counting what ended; never for rows a person can select.
 */
export function useInstantRunTicketsIncludingClosed(
  projectId: string | null,
  moduleId: string | null,
): InstantRunTicket[] {
  return useTicketRows(projectId, moduleId, true).tickets;
}

function useTicketRows(
  projectId: string | null,
  moduleId: string | null,
  includeClosed: boolean,
): { tickets: InstantRunTicket[]; resolved: boolean } {
  const skip = !projectId || !moduleId;
  const query = useQuery(InstantRunTicketsDocument, {
    client: studioApolloClient(),
    variables: {
      projectId: projectId ?? "",
      moduleId: moduleId ?? "",
    },
    skip,
  });
  const rows = query.data?.tickets;
  const tickets = useMemo(
    () => (rows
      ? (includeClosed ? rows : rows.filter(isOpen)).map(presentTicket)
      : EMPTY_TICKETS),
    [rows, includeClosed],
  );
  return { tickets, resolved: !skip && (rows !== undefined || query.error !== undefined) };
}

const ticketsOperationName = documentOperationName(InstantRunTicketsDocument);

/**
 * The ticket row for one run from the module lists this page holds, or null
 * when none lists it or the chat was closed. Apollo owns the rows; this only
 * reads them.
 */
export function instantRunTicketFor(runId: string): InstantRunTicket | null {
  for (const observable of studioApolloClient().getObservableQueries("active")) {
    if (documentOperationName(observable.options.query) !== ticketsOperationName) continue;
    const data = observable.getCurrentResult().data as InstantRunTicketsQuery | undefined;
    const row = data?.tickets?.find((ticket) => ticket.agent_run_id === runId);
    if (row) return isOpen(row) ? presentTicket(row) : null;
  }
  return null;
}
