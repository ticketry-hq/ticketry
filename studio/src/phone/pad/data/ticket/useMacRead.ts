import type { OperationVariables, TypedDocumentNode } from "@apollo/client";
import { useQuery } from "@apollo/client/react";
import { useEffect, useMemo, useState } from "react";

import { studioApolloClient } from "../../../../shared/apollo/client";
import type { ChangeSignal } from "../../../data/live/changeSignal";
import type { Loaded } from "../../../data/phoneData";
import { usePhoneSession } from "../../../data/phoneSession";
import { phoneLinkFailure } from "../../../link/phoneLinkFailure";

/**
 * One read about a ticket, made when its screen opens and again whenever the
 * ticket or `refreshKey` changes. What was read stays while a newer answer is
 * on its way or the Mac is gone. Use it in a component keyed by the ticket.
 */
export function useMacRead<TData, TVariables extends OperationVariables>({
  document,
  variables,
  ticketId,
  ticketChanges,
  refreshKey = "",
  skip = false,
}: {
  document: TypedDocumentNode<TData, TVariables>;
  variables: TVariables;
  ticketId: string;
  ticketChanges: ChangeSignal;
  refreshKey?: string;
  skip?: boolean;
}): Loaded<TData> {
  const client = studioApolloClient();
  const { connection } = usePhoneSession();
  const live = connection.state === "live";
  const asked = JSON.stringify(variables);
  const { data, previousData } = useQuery<TData>(document, {
    client, variables, skip, fetchPolicy: "cache-only",
  });
  const [failure, setFailure] = useState<{ asked: string; message: string } | null>(null);

  useEffect(() => {
    if (!live || skip) return;
    let latest = 0;
    const load = async () => {
      const turn = (latest += 1);
      try {
        await client.query<TData>({
          query: document,
          variables: JSON.parse(asked) as TVariables,
          fetchPolicy: "network-only",
          // Joining a read that began before the change would show the old answer.
          context: { queryDeduplication: false },
        });
        if (turn === latest) setFailure(null);
      } catch (error) {
        if (turn !== latest) return;
        const message = phoneLinkFailure(error)?.code === "unreachable"
          ? "Your Mac did not answer."
          : "Your Mac could not read it.";
        setFailure({ asked, message });
      }
    };
    void load();
    const stop = ticketChanges.on(ticketId, () => void load());
    return () => {
      latest = -1;
      stop();
    };
  }, [client, document, asked, live, skip, ticketChanges, ticketId, refreshKey]);

  const value = (data ?? previousData) as TData | undefined;
  return useMemo(() => {
    if (value) return { status: "ready", value };
    if (failure?.asked === asked) return { status: "failed", message: failure.message };
    return connection.state === "offline"
      ? { status: "failed", message: "Your Mac is offline." }
      : { status: "loading" };
  }, [value, failure, asked, connection.state]);
}

export function mapLoaded<T, U>(loaded: Loaded<T>, change: (value: T) => U): Loaded<U> {
  return loaded.status === "ready" ? { status: "ready", value: change(loaded.value) } : loaded;
}
