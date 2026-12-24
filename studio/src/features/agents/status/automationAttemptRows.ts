import { gql, type Reference } from "@apollo/client";

import { studioApolloClient } from "../../../shared/apollo/client";
import type { AutomationAttemptRecord } from "./types";

/** The fields every held Automation Attempt row carries. */
export const AutomationAttemptStatusFragment = gql`
  fragment AutomationAttemptStatusFields on AutomationAttemptStatus {
    __typename
    rootAttemptId
    attemptId
    retryOfAttemptId
    workItemId
    status
    error
    failure
    retryable
    agentRunId
    deliveryMode
    updatedAt
  }
`;

/** One Automation Attempt lineage as Apollo stores it, keyed by its root. */
export interface CachedAttempt {
  __typename: "AutomationAttemptStatus";
  rootAttemptId: string;
  attemptId: string;
  retryOfAttemptId: string | null;
  workItemId: string;
  status: string;
  error: string | null;
  failure: AutomationAttemptRecord["failure"];
  retryable: boolean;
  agentRunId: string | null;
  deliveryMode: AutomationAttemptRecord["delivery_mode"];
  updatedAt: string;
}

export function cacheAttempt(attempt: AutomationAttemptRecord): CachedAttempt {
  return {
    __typename: "AutomationAttemptStatus",
    rootAttemptId: attempt.root_attempt_id,
    attemptId: attempt.attempt_id,
    retryOfAttemptId: attempt.retry_of_attempt_id,
    workItemId: attempt.work_item_id,
    status: attempt.status,
    error: attempt.error,
    failure: attempt.failure,
    retryable: attempt.retryable,
    agentRunId: attempt.agent_run_id,
    // An attempt from a build that predates the delivery column carries no
    // mode at all. The cache rejects a write with a field missing — and a
    // rejected write loses the whole holding, not just the mode — so absent
    // is normalised to "not delivered" here.
    deliveryMode: attempt.delivery_mode ?? null,
    updatedAt: attempt.updated_at,
  };
}

export function attemptRecord(attempt: CachedAttempt): AutomationAttemptRecord {
  return {
    attempt_id: attempt.attemptId,
    root_attempt_id: attempt.rootAttemptId,
    retry_of_attempt_id: attempt.retryOfAttemptId,
    work_item_id: attempt.workItemId,
    status: attempt.status as AutomationAttemptRecord["status"],
    error: attempt.error,
    failure: attempt.failure,
    retryable: attempt.retryable,
    agent_run_id: attempt.agentRunId,
    delivery_mode: attempt.deliveryMode as AutomationAttemptRecord["delivery_mode"],
    updated_at: attempt.updatedAt,
  };
}

/** One published change to a project's attempts. */
export type AttemptChange =
  | { readonly kind: "upsert"; readonly attempt: AutomationAttemptRecord }
  /** Drops the lineage only while `attemptId` is still its newest attempt. */
  | { readonly kind: "drop"; readonly rootAttemptId: string; readonly attemptId: string };

/**
 * Apply `changes` in order to the attempts a project holds, in one cache write.
 * An upserted lineage becomes the newest entry.
 *
 * Only the changed rows are read, identified and written; every other row stays
 * the reference the holding already has. A replayed backlog of a few hundred
 * attempts would otherwise be rebuilt per write, and the WebView keeps what
 * that allocates as heap.
 */
export function writeAttemptChanges(
  projectId: string,
  changes: readonly AttemptChange[],
): void {
  const { cache } = studioApolloClient();
  const identify = (rootAttemptId: string) =>
    cache.identify({ __typename: "AutomationAttemptStatus", rootAttemptId })!;
  // Each touched lineage's outcome, newest last; null once it is dropped.
  const outcome = new Map<string, CachedAttempt | null>();
  const newestAttemptId = (rootAttemptId: string) =>
    (outcome.has(rootAttemptId)
      ? outcome.get(rootAttemptId)
      : cache.readFragment<CachedAttempt>({
        id: identify(rootAttemptId), fragment: AutomationAttemptStatusFragment,
      }))?.attemptId;
  for (const change of changes) {
    if (change.kind === "upsert") {
      const row = cacheAttempt(change.attempt);
      outcome.delete(row.rootAttemptId);
      outcome.set(row.rootAttemptId, row);
    } else if (newestAttemptId(change.rootAttemptId) === change.attemptId) {
      outcome.set(change.rootAttemptId, null);
    }
  }
  if (outcome.size === 0) return;
  const rows = [...outcome.values()].filter((row) => row !== null);
  const touched = new Set([...outcome.keys()].map(identify));
  cache.batch({
    update: (batched) => {
      for (const data of rows) {
        batched.writeFragment<CachedAttempt>({ fragment: AutomationAttemptStatusFragment, data });
      }
      batched.modify<{ automationAttempts: readonly Reference[] }>({
        id: cache.identify({ __typename: "ProjectRunStatus", projectId }),
        fields: {
          automationAttempts: (held) => [
            ...(held as readonly Reference[]).filter(({ __ref }) => !touched.has(__ref)),
            ...rows.map((row): Reference => ({ __ref: identify(row.rootAttemptId) })),
          ],
        },
      });
    },
  });
  // A replaced row keeps its identity; only a dropped one can become garbage.
  if (rows.length < outcome.size) cache.gc();
}
