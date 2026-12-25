import type { OperationVariables } from "@apollo/client";
import { useQuery } from "@apollo/client/react";
import type { TypedDocumentNode } from "@graphql-typed-document-node/core";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import { studioApolloClient } from "../../../../shared/apollo/client";
import { FoundationGraphQlError } from "../../../../shared/apollo/errorLink";
import { failureMessage } from "../../../data/actions/refusalMessages";
import type { ChangeSignal } from "../../../data/live/changeSignal";
import { usePhoneSession } from "../../../data/phoneSession";
import { phoneLinkFailure } from "../../../link/phoneLinkFailure";
import type { Fresh } from "./changesData";

/** Why a reading failed: the Mac's own sentence when it gave one. */
export function readingProblem(error: unknown): string {
  const failure = phoneLinkFailure(error);
  if (failure?.code === "unreachable") return "Your Mac did not answer.";
  return !failure && error instanceof FoundationGraphQlError ? error.message : failureMessage(error);
}

/**
 * One reading of Git on the Mac, which nothing announces. It is read again
 * after a reconnect, on returning to the app, when `stamp` changes, and when
 * `signal` says that something was done to `topic`.
 */
export function useFreshRead<Data, Variables extends OperationVariables, T>(options: {
  document: TypedDocumentNode<Data, Variables>;
  variables: Variables;
  signal: ChangeSignal;
  topic: string;
  stamp: string;
  /** Must be stable. */
  adapt(data: Data): T;
}): Fresh<T> {
  const { document, signal, topic, adapt } = options;
  const client = studioApolloClient();
  const text = JSON.stringify(options.variables);
  const variables = useMemo(() => JSON.parse(text) as Variables, [text]);
  const live = usePhoneSession((state) => state.connection.state === "live");
  const { data } = useQuery(document, { client, variables, fetchPolicy: "cache-only" });

  /** What the newest answer was an answer to. */
  const subject = `${text}|${options.stamp}`;
  const [answered, setAnswered] = useState<string | null>(null);
  const [failure, setFailure] = useState<{ text: string; message: string } | null>(null);
  const newest = useRef(0);
  const isReading = useRef(false);

  const readNow = useCallback(async () => {
    const turn = ++newest.current;
    isReading.current = true;
    setAnswered(null);
    // Whatever went wrong before is being tried again now.
    setFailure(null);
    try {
      await client.query({
        query: document,
        variables,
        fetchPolicy: "network-only",
        // Joining a reading that began before the change would show the old state.
        context: { queryDeduplication: false },
      });
      if (turn === newest.current) setAnswered(subject);
    } catch (error) {
      if (turn === newest.current) setFailure({ text, message: readingProblem(error) });
    } finally {
      if (turn === newest.current) isReading.current = false;
    }
  }, [client, document, subject, text, variables]);

  useEffect(() => {
    if (!live) {
      newest.current += 1;
      isReading.current = false;
      setAnswered(null);
      return;
    }
    void readNow();
    const onVisibility = () => {
      if (window.document.visibilityState === "visible") void readNow();
      else setAnswered(null);
    };
    window.document.addEventListener("visibilitychange", onVisibility);
    const stopListening = signal.on(topic, () => void readNow());
    return () => {
      stopListening();
      window.document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [readNow, live, signal, topic]);

  /** The person's own try. A second tap waits for the first one's answer. */
  const again = useCallback(() => {
    if (!isReading.current) void readNow();
  }, [readNow]);

  const value = useMemo(() => (data ? { of: adapt(data as Data) } : null), [adapt, data]);
  const problem = failure?.text === text ? failure.message : null;
  return useMemo(() => ({
    read: value
      ? { status: "ready", value: value.of }
      : problem || !live
        ? { status: "failed", message: problem ?? "Your Mac is offline." }
        : { status: "loading" },
    current: live && answered === subject,
    problem,
    again,
  }), [again, answered, live, problem, subject, value]);
}
