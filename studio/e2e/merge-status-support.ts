import type { Page } from "@playwright/test";
import type { ExecutionModuleMergeQueueAttemptsQuery, ExecutionModuleMergeQueueItemsQuery, ExecutionModuleMergeQueueRunsQuery } from "../src/features/execution/generated/moduleMergeQueue.documents";

/** Only generated pipeline reads are fixtures; normal item navigation stays real. */
export async function mockModuleMergeQueue(page: Page, issueIds: string[]) {
  const timestamp = "2026-10-13T00:00:00Z";
  const items: ExecutionModuleMergeQueueItemsQuery = { items: { nodes: issueIds.map((id, index) => ({ id, sequenceId: 700 + index, project: { slug: "MERGE" } })) } };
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

/** Controlled server frames travel through the production SSE/status consumer. */
export async function installMergeStatusFeed(page: Page) {
  await page.addInitScript(() => {
    const originalFetch = window.fetch.bind(window);
    window.fetch = async (input, init) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      if (!url.endsWith("/graphql/subscribe") || typeof init?.body !== "string") return originalFetch(input, init);
      const body = JSON.parse(init.body) as { request: string };
      const request = JSON.parse(body.request) as { operationName: string; variables: { projectId: string; afterCursor?: number } };
      if (request.operationName !== "RunStatusStream") return originalFetch(input, init);
      let cursor = request.variables.afterCursor ?? 0;
      const encoder = new TextEncoder();
      const stream = new ReadableStream<Uint8Array>({
        start(controller) {
          const emit = (frame: unknown) => controller.enqueue(encoder.encode(`data: ${JSON.stringify({ type: "next", payload: { data: { run_status_stream: frame } } })}\n\n`));
          emit({ __typename: "RunStatusCaughtUp", project_id: request.variables.projectId, cursor });
          const changed = (event: Event) => {
            const workItemId = (event as CustomEvent<string>).detail;
            emit({ __typename: "RunStatusEvent", project_id: request.variables.projectId, cursor: ++cursor,
              event_id: `merge-browser-${cursor}`, event_kind: "stage_pipeline_changed", payload_version: 1,
              subject_kind: "work_item", subject_id: workItemId, work_item_id: workItemId,
              agent_run_id: null, automation_attempt_id: null, payload: {}, committed_at: new Date().toISOString() });
          };
          window.addEventListener("merge-browser-status", changed);
          init.signal?.addEventListener("abort", () => {
            window.removeEventListener("merge-browser-status", changed);
            controller.close();
          }, { once: true });
        },
      });
      return new Response(stream, { headers: { "Content-Type": "text/event-stream" } });
    };
  });
}

export async function emitMergeChanged(page: Page, workItemId: string) {
  await page.evaluate(id => window.dispatchEvent(new CustomEvent("merge-browser-status", { detail: id })), workItemId);
}
