import { useQuery } from "@apollo/client/react";
import { useCallback, useEffect, useMemo, useState } from "react";

import { WorkTrackerWorkItemDocument } from "../../features/work-items/generated/workItems.documents";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../shared/apollo/client";
import { phoneLinkFailure } from "../link/phoneLinkFailure";
import type { ChangeSignal } from "./live/changeSignal";
import type { Connection, Loaded, TicketDetail } from "./phoneData";

/** One ticket's description, read when its screen opens and whenever it changes. */
export function useTicketDetail(
  ticketChanges: ChangeSignal,
  ticketId: string,
  connection: Connection["state"],
): Loaded<TicketDetail> {
  const variables = { id: compactWorktrackerId(ticketId) };
  const client = studioApolloClient();
  const { data } = useQuery(WorkTrackerWorkItemDocument, {
    client,
    variables,
    fetchPolicy: "cache-only",
  });
  const [failure, setFailure] = useState<{ ticketId: string; message: string } | null>(null);
  const live = connection === "live";

  const load = useCallback(async () => {
    try {
      const answer = await client.query({
        query: WorkTrackerWorkItemDocument,
        variables: { id: compactWorktrackerId(ticketId) },
        fetchPolicy: "network-only",
        // Joining a read that began before the change would show the old text.
        context: { queryDeduplication: false },
      });
      setFailure(answer.data?.work_item.nodes.length
        ? null
        : { ticketId, message: "It is no longer on your Mac." });
    } catch (error) {
      setFailure({
        ticketId,
        message: phoneLinkFailure(error)?.code === "unreachable"
          ? "Your Mac did not answer."
          : "Your Mac could not read it.",
      });
    }
  }, [client, ticketId]);

  useEffect(() => {
    if (!live) return;
    void load();
    return ticketChanges.on(ticketId, () => void load());
  }, [live, load, ticketChanges, ticketId]);

  const description = data?.work_item?.nodes?.[0]?.description;
  return useMemo(() => {
    if (typeof description === "string") {
      return { status: "ready", value: { ticketId, description } };
    }
    if (failure?.ticketId === ticketId) return { status: "failed", message: failure.message };
    return connection === "offline"
      ? { status: "failed", message: "Your Mac is offline." }
      : { status: "loading" };
  }, [connection, description, failure, ticketId]);
}
