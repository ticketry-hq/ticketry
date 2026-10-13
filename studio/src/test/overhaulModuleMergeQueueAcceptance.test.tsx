import { act, screen, waitFor, within } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { ModuleMergeQueue } from "../features/execution/ModuleMergeQueue";
import { statusStreamFeed } from "../features/agents/status/stream/statusStreamFeed";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { fixture, mountStudio } from "./seam";
import { statusFeedTransport } from "./statusStreamFeedFixture";

afterEach(() => statusStreamFeed.stop());

function queueBoundary({ paused = false } = {}) {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  let integrated = false;
  const execute: typeof http.executeGraphQl = async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "ExecutionModuleMergeQueueItems") return { items: { __typename: "WorktrackerIssueConnection", nodes: [1, 2, 3, 4].map((n) => ({ __typename: "WorktrackerIssue", id: `child-${n}`, sequenceId: n, project: { __typename: "WorktrackerProject", slug: "CODING" } })) } } as never;
    if (operation === "ExecutionModuleMergeQueueRuns") return { runs: { __typename: "StagePipelineRunsConnection", nodes: [1, 2, 3, 4].map((n) => ({ __typename: "StagePipelineRuns", id: `run-${n}`, issueId: `child-${n}`, status: "running", currentStepIndex: 1, heldReason: null, createdAt: "2026-10-13T10:00:00Z", updatedAt: "2026-10-13T10:00:00Z" })) } } as never;
    if (operation === "ExecutionModuleMergeQueueAttempts") return { attempts: { __typename: "StagePipelineStepAttemptsConnection", nodes: [
      { id: "attempt-1", pipelineRunId: "run-1", stepIndex: 1, attemptNumber: 1, status: integrated ? "succeeded" : "running", mergePhase: integrated ? "integrated" : "rebasing", requestedAt: "2026-10-13T10:00:00Z", createdAt: "2026-10-13T10:00:00Z", updatedAt: "2026-10-13T10:00:00Z", output: null, failureReason: null, integratedRange: null },
      ...[3, 2].map((n) => ({ id: `attempt-${n}`, pipelineRunId: `run-${n}`, stepIndex: 1, attemptNumber: 1, status: paused && n === 2 ? "interrupted" : "pending", mergePhase: paused && n === 2 ? "blocked_on_base" : "waiting_for_turn", requestedAt: `2026-10-13T10:00:0${n}Z`, createdAt: "2026-10-13T10:00:00Z", updatedAt: "2026-10-13T10:00:00Z", output: null, failureReason: null, integratedRange: null })),
      { id: "old-attempt-4", pipelineRunId: "run-4", stepIndex: 1, attemptNumber: 1, status: "failed", mergePhase: "rebasing", requestedAt: "2026-10-13T09:00:00Z", createdAt: "2026-10-13T09:00:00Z", updatedAt: "2026-10-13T09:00:00Z", output: "failed", failureReason: "check failed", integratedRange: null },
    ].map((row) => ({ __typename: "StagePipelineStepAttempts", ...row })) } } as never;
    return http.executeGraphQl(document, variables);
  };
  return { mount: () => mountStudio({ http, graphQlExecute: execute, children: <ModuleMergeQueue moduleId="module-1" /> }), integrate: () => { integrated = true; } };
}

function visibleQueue() {
  return within(screen.getByRole("list", { name: "Merge queue" })).getAllByRole("listitem").map((row) => row.textContent);
}

it("[overhaul-916] shows the module merge holder first and pending children in FIFO order", async () => {
  const server = queueBoundary();
  server.mount();
  await screen.findByText("CODING-1 · merging");
  expect(visibleQueue()).toEqual(["CODING-1 · merging", "CODING-2 · #1 in merge queue", "CODING-3 · #2 in merge queue"]);
});

it("[overhaul-917] converges the visible root merge queue after a pipeline status fact without reload", async () => {
  const server = queueBoundary();
  server.mount();
  await screen.findByText("CODING-1 · merging");
  const feed = statusFeedTransport();
  statusStreamFeed.resetCursors("project-1");
  statusStreamFeed.start("project-1", { createProxy: feed.createProxy });
  await waitFor(() => expect(feed.ready()).toBe(true));
  server.integrate();
  act(() => feed.send({ __typename: "RunStatusEvent", cursor: 101, event_id: "merge-progress-101", project_id: "project-1", event_kind: "stage_pipeline_changed", payload_version: 1, subject_kind: "work_item", subject_id: "child-1", work_item_id: "child-1", agent_run_id: null, automation_attempt_id: null, payload: {}, committed_at: "2026-10-13T10:00:04Z" }));
  await waitFor(() => expect(visibleQueue()).toEqual(["CODING-2 · #1 in merge queue", "CODING-3 · #2 in merge queue"]));
});

it("[overhaul-918] keeps a child paused on a dirty base in its original FIFO queue position", async () => {
  const server = queueBoundary({ paused: true });
  server.mount();
  await screen.findByText("CODING-1 · merging");
  expect(visibleQueue()).toEqual(["CODING-1 · merging", "CODING-2 · #1 in merge queue · paused because the base checkout is dirty", "CODING-3 · #2 in merge queue"]);
});
