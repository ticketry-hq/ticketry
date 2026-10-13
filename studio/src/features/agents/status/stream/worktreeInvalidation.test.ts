import { afterEach, describe, expect, it, vi } from "vitest";

import { createBrowserRuntime, initializeStudioRuntime } from "../../../../runtime";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { CurrentWorktreesDocument } from "../../worktrees/generated/currentWorktrees.documents";
import { WorktreeRunRecoveryDocument } from "../../worktrees/generated/worktreeRunRecovery.documents";
import { WorktreeStatusDocument } from "../../worktrees/generated/worktreeStatus.documents";
import {
  createWorktreeInvalidator,
  refreshWorktreeHoldings,
} from "./worktreeInvalidation";

afterEach(() => {
  vi.restoreAllMocks();
  initializeStudioRuntime(createBrowserRuntime({ environment: {} }));
});

describe("converging worktree holdings through Apollo", () => {
  it("refreshes active Merge queue reads when a pipeline changes", () => {
    const refetch = vi.spyOn(studioApolloClient(), "refetchQueries").mockResolvedValue([]);
    const invalidator = createWorktreeInvalidator();
    invalidator.recordPipeline("child-1");
    invalidator.flush();
    const options = refetch.mock.calls[0][0] as { onQueryUpdated: (query: unknown) => unknown };
    for (const queryName of ["ExecutionModuleMergeQueueItems", "ExecutionModuleMergeQueueRuns", "ExecutionModuleMergeQueueAttempts"]) {
      const reread = vi.fn();
      options.onQueryUpdated({ queryName, variables: {}, refetch: reread });
      expect(reread).toHaveBeenCalledOnce();
    }
  });
  it("queues an Apollo refetch for the changed checkout owner", () => {
    const refetch = vi
      .spyOn(studioApolloClient(), "refetchQueries")
      .mockResolvedValue([]);
    const invalidator = createWorktreeInvalidator(50);

    invalidator.record("owner-1");
    invalidator.flush();

    expect(refetch).toHaveBeenCalledWith(expect.objectContaining({
      include: "active",
      onQueryUpdated: expect.any(Function),
    }));
  });

  it("refreshes every active worktree status and current-worktrees query through Apollo", async () => {
    const refetch = vi
      .spyOn(studioApolloClient(), "refetchQueries")
      .mockResolvedValue([]);

    await refreshWorktreeHoldings();

    expect(refetch).toHaveBeenCalledWith({
      include: [WorktreeStatusDocument, CurrentWorktreesDocument, WorktreeRunRecoveryDocument, "ExecutionModuleMergeQueueItems", "ExecutionModuleMergeQueueRuns", "ExecutionModuleMergeQueueAttempts"],
      updateCache: expect.any(Function),
    });
  });
});
