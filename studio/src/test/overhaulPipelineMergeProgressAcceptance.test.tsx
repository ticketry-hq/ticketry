import { MockedProvider } from "@apollo/client/testing/react";
import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { StagePipelineProgress } from "../features/stage-pipelines/StagePipelineProgress";
import {
  ExecutionModuleMergeQueueItemsDocument,
  ExecutionModuleMergeQueueRunsDocument,
  ExecutionModuleMergeQueueAttemptsDocument,
} from "../features/execution/generated/moduleMergeQueue.documents";

const edition = vi.hoisted(() => ({ core: true }));
vi.mock("../shared/config/edition", () => ({ editionHas: () => edition.core }));
beforeEach(() => { edition.core = true; });

it("[overhaul-915] retains the exhausted attempt's failure while held", async () => {
  mountProgress("rebasing", { status: "failed", pipelineStatus: "held", attemptNumber: 3, output: "Merge retry budget exhausted" });
  expect(await screen.findByText("failed attempt 3 of 3")).toBeInTheDocument();
  expect(screen.getByText("held")).toBeInTheDocument();
  fireEvent.click(screen.getByText("Last failure output"));
  expect(screen.getByText("Merge retry budget exhausted")).toBeVisible();
});

it("[overhaul-914] shows checkout verification before checks rerun", async () => {
  mountProgress("verifying");
  expect(await screen.findByText("verifying checkout")).toBeInTheDocument();
});

it("[overhaul-913] preserves the integrated range while the pipeline is held", async () => {
  const reason = "success_transition_refused: Configure a pipeline success state and retry.";
  mountProgress("integrated", { status: "passed", pipelineStatus: "held", range: "abc123..def456", currentStepIndex: 2, heldReason: reason });
  expect(await screen.findByText("held")).toBeInTheDocument();
  expect(screen.getByText("integrated · abc123..def456")).toBeInTheDocument();
  expect(screen.getByText(reason)).toBeInTheDocument();
  expect(screen.queryByText("Last failure output")).not.toBeInTheDocument();
});

it("[overhaul-912] lets the owner expand the last failed attempt's output", async () => {
  mountProgress("rebasing", { status: "failed", output: "Rebase conflict in src/main.ts" });
  expect(await screen.findByText("failed attempt 2 of 3")).toBeInTheDocument();
  const expand = screen.getByText("Last failure output");
  expect(expand.closest("details")).not.toHaveAttribute("open");
  fireEvent.click(expand);
  expect(expand.closest("details")).toHaveAttribute("open");
  expect(screen.getByText("Rebase conflict in src/main.ts")).toBeVisible();
});

it("[overhaul-911] shows the integrated commit range", async () => {
  mountProgress("integrated", { status: "succeeded", range: "abc123..def456" });
  expect(await screen.findByText("integrated · abc123..def456")).toBeInTheDocument();
});

it("[overhaul-910] displays the child's blocked_on_base phase", async () => {
  mountProgress("blocked_on_base");
  expect(await screen.findByText("paused because the base checkout is dirty")).toBeInTheDocument();
});

it("[overhaul-909] displays the child's integrating phase", async () => {
  mountProgress("integrating");
  expect(await screen.findByText("integrating")).toBeInTheDocument();
});

it("[overhaul-908] displays the child's checking phase", async () => {
  mountProgress("checking");
  expect(await screen.findByText("re-running checks")).toBeInTheDocument();
});

function mountProgress(phase: string | null, options: {
  status?: string; pipelineStatus?: string; output?: string; range?: string; attemptNumber?: number; currentStepIndex?: number; heldReason?: string;
} = {}) {
  const time = "2026-10-13T00:00:00Z";
  const runs = ["holder", "child"].map((id) => ({
    __typename: "StagePipelineRuns", id: `run-${id}`, issueId: id,
    status: id === "child" ? options.pipelineStatus ?? "running" : "running",
    currentStepIndex: id === "child" ? options.currentStepIndex ?? 1 : 1, heldReason: id === "child" ? options.heldReason ?? null : null, createdAt: time, updatedAt: time,
  }));
  const attempts = ["holder", "child"].map((id) => ({
    __typename: "StagePipelineStepAttempts", id: `attempt-${id}`, pipelineRunId: `run-${id}`,
    stepIndex: 1, attemptNumber: id === "child" ? options.attemptNumber ?? 2 : 2, status: id === "child" ? options.status ?? "running" : "running",
    mergePhase: id === "child" ? phase : "rebasing",
    requestedAt: id === "holder" ? "2026-10-12T00:00:00Z" : time,
    createdAt: time, updatedAt: time, output: id === "child" ? options.output ?? null : null,
    failureReason: null, integratedRange: id === "child" ? options.range ?? null : null,
  }));
  return render(<MockedProvider mocks={[
    { request: { query: ExecutionModuleMergeQueueItemsDocument, variables: { moduleId: "module" } },
      result: { data: { items: { __typename: "WorktrackerIssueConnection", nodes: [
        { __typename: "WorktrackerIssue", id: "holder", sequenceId: 10, project: { __typename: "WorktrackerProject", slug: "CODING" } },
        { __typename: "WorktrackerIssue", id: "child", sequenceId: 11, project: { __typename: "WorktrackerProject", slug: "CODING" } },
      ] } } } },
    { request: { query: ExecutionModuleMergeQueueRunsDocument, variables: { issueIds: ["holder", "child"] } },
      result: { data: { runs: { __typename: "StagePipelineRunsConnection", nodes: runs } } } },
    { request: { query: ExecutionModuleMergeQueueAttemptsDocument, variables: { runIds: ["run-holder", "run-child"] } },
      result: { data: { attempts: { __typename: "StagePipelineStepAttemptsConnection", nodes: attempts } } } },
  ]}><StagePipelineProgress issueId="child" moduleId="module" /></MockedProvider>);
}

it("[overhaul-906] shows the child waiting position and the module turn holder", async () => {
  mountProgress("waiting_for_turn");
  expect(await screen.findByText("#1 in merge queue · CODING-10 merging")).toBeInTheDocument();
});

it("[overhaul-907] follows the child's rebase phase", async () => {
  mountProgress("rebasing");
  expect(await screen.findByText("rebasing")).toBeInTheDocument();
});
