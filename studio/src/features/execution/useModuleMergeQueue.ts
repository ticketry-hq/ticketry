import { skipToken, useQuery } from "@apollo/client/react";
import { editionHas } from "../../shared/config/edition";
import { compactWorktrackerId } from "../../shared/api/generatedWorktracker";
import {
  ExecutionModuleMergeQueueItemsDocument,
  ExecutionModuleMergeQueueRunsDocument,
  ExecutionModuleMergeQueueAttemptsDocument,
  type ExecutionModuleMergeQueueRunsQuery,
  type ExecutionModuleMergeQueueAttemptsQuery,
} from "./generated/moduleMergeQueue.documents";

export type ModuleMergePipeline = ExecutionModuleMergeQueueRunsQuery["runs"]["nodes"][number];
export type ModuleMergeAttempt = ExecutionModuleMergeQueueAttemptsQuery["attempts"]["nodes"][number];

export interface ModuleMergeQueueRow {
  issueId: string;
  issueKey: string;
  pipeline: ModuleMergePipeline;
  attempt: ModuleMergeAttempt;
  queuePosition: number;
  isHolder: boolean;
}

/** Module-scoped generated reads share Apollo records with every visible child. */
export function useModuleMergeQueue(moduleId: string | null) {
  const enabled = editionHas("stagePipelines") && Boolean(moduleId);
  const itemQuery = useQuery(ExecutionModuleMergeQueueItemsDocument, enabled
    ? { variables: { moduleId: compactWorktrackerId(moduleId!) }, fetchPolicy: "cache-and-network" } : skipToken);
  const items = enabled ? itemQuery.data?.items.nodes ?? [] : [];
  const issueIds = items.map((item) => item.id);
  const runQuery = useQuery(ExecutionModuleMergeQueueRunsDocument, enabled && issueIds.length
    ? { variables: { issueIds }, fetchPolicy: "cache-and-network" } : skipToken);
  const runs = enabled && issueIds.length ? runQuery.data?.runs.nodes ?? [] : [];
  const runIds = runs.map((run) => run.id);
  const attemptQuery = useQuery(ExecutionModuleMergeQueueAttemptsDocument, enabled && runIds.length
    ? { variables: { runIds }, fetchPolicy: "cache-and-network" } : skipToken);
  const attempts = enabled && runIds.length ? attemptQuery.data?.attempts.nodes ?? [] : [];

  const currentRuns = new Map<string, ModuleMergePipeline>();
  for (const run of [...runs].sort((a, b) => b.createdAt.localeCompare(a.createdAt) || b.id.localeCompare(a.id))) {
    if (!currentRuns.has(run.issueId)) currentRuns.set(run.issueId, run);
  }
  const currentAttempts = new Map<string, ModuleMergeAttempt>();
  for (const attempt of [...attempts].sort((a, b) => b.attemptNumber - a.attemptNumber || b.updatedAt.localeCompare(a.updatedAt) || b.id.localeCompare(a.id))) {
    if (!currentAttempts.has(attempt.pipelineRunId)) currentAttempts.set(attempt.pipelineRunId, attempt);
  }
  const queued: Omit<ModuleMergeQueueRow, "queuePosition">[] = [];
  for (const item of items) {
    const pipeline = currentRuns.get(item.id);
    if (!pipeline || pipeline.status !== "running") continue;
    const attempt = currentAttempts.get(pipeline.id);
    if (!attempt || attempt.stepIndex !== pipeline.currentStepIndex || !attempt.requestedAt) continue;
    const interruptedWaiter = attempt.status === "interrupted"
      && ["waiting_for_turn", "blocked_on_base"].includes(attempt.mergePhase ?? "");
    if (!["pending", "running"].includes(attempt.status) && !interruptedWaiter) continue;
    const isHolder = attempt.status === "running"
      && ["rebasing", "verifying", "checking", "integrating"].includes(attempt.mergePhase ?? "");
    if (!isHolder && !["waiting_for_turn", "blocked_on_base"].includes(attempt.mergePhase ?? "")) continue;
    queued.push({ issueId: item.id, issueKey: `${item.project?.slug ?? ""}-${item.sequenceId}`, pipeline, attempt, isHolder });
  }
  queued.sort((a, b) => Number(b.isHolder) - Number(a.isHolder)
    || a.attempt.requestedAt!.localeCompare(b.attempt.requestedAt!) || a.attempt.id.localeCompare(b.attempt.id));
  let position = 0;
  const queue = queued.map((row): ModuleMergeQueueRow => ({ ...row, queuePosition: row.isHolder ? 0 : ++position }));
  return {
    items, runs, attempts, queue,
    loading: enabled && (itemQuery.loading || runQuery.loading || attemptQuery.loading),
    error: itemQuery.error ?? runQuery.error ?? attemptQuery.error,
  };
}
