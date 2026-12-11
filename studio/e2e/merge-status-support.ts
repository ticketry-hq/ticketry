import type { Page } from "@playwright/test";
import { emitControlledStatus, installControlledStatusFeed } from "./status-feed-support";
import type { ExecutionModuleMergeQueueAttemptsQuery, ExecutionModuleMergeQueueItemsQuery, ExecutionModuleMergeQueueRunsQuery } from "../src/features/execution/generated/moduleMergeQueue.documents";

/** Only generated pipeline reads are fixtures; normal item navigation stays real. */
export async function mockModuleMergeQueue(page: Page, issueIds: string[]) {
  const timestamp = "2026-10-13T00:00:00Z";
  const items: ExecutionModuleMergeQueueItemsQuery = { items: { nodes: issueIds.map((id, index) => ({ id, sequenceId: String(700 + index), project: { slug: "MERGE" } })) } };
  const runs: ExecutionModuleMergeQueueRunsQuery = { runs: { nodes: issueIds.map((issueId, index) => ({ id: `browser-pipeline-${index}`, issueId, status: "running", currentStepIndex: 1, heldReason: null, createdAt: timestamp, updatedAt: timestamp })) } };
  let attempts: ExecutionModuleMergeQueueAttemptsQuery = { attempts: { nodes: issueIds.map((_, index) => ({ id: `browser-attempt-${index}`, pipelineRunId: `browser-pipeline-${index}`, stepIndex: 1, attemptNumber: 1, status: "running", mergePhase: index === 0 ? "rebasing" : "waiting_for_turn", requestedAt: `2026-10-13T00:00:0${index}Z`, createdAt: timestamp, updatedAt: timestamp, output: null, failureReason: null, integratedRange: null })).reverse() } };
  await page.route("**/graphql", async route => {
    const operation = route.request().postDataJSON()?.operationName;
    const data = operation === "ExecutionModuleMergeQueueItems" ? items : operation === "ExecutionModuleMergeQueueRuns" ? runs : operation === "ExecutionModuleMergeQueueAttempts" ? attempts : null;
    if (data) await route.fulfill({ json: { data } });
    else await route.fallback();
  });
  return {
    setPhase(index: number, mergePhase: string, patch: Partial<ExecutionModuleMergeQueueAttemptsQuery["attempts"]["nodes"][number]> = {}) {
      attempts = { attempts: { nodes: attempts.attempts.nodes.map(row => row.pipelineRunId === `browser-pipeline-${index}` ? { ...row, mergePhase, ...patch } : row) } };
    },
    clear() {
      attempts = { attempts: { nodes: [] } };
    },
    advance() {
      attempts = { attempts: { nodes: attempts.attempts.nodes.map(row => row.pipelineRunId === "browser-pipeline-0"
        ? { ...row, status: "succeeded", mergePhase: "integrated", integratedRange: "abc123..def456" }
        : row.pipelineRunId === "browser-pipeline-1" ? { ...row, mergePhase: "integrating" } : row) } };
    },
  };
}

export async function installMergeStatusFeed(page: Page) {
  await installControlledStatusFeed(page);
}

export async function emitMergeChanged(page: Page, workItemId: string) {
  await emitControlledStatus(page, {
    event_kind: "stage_pipeline_changed",
    subject_kind: "work_item",
    subject_id: workItemId,
    work_item_id: workItemId,
    payload: {},
  });
}
