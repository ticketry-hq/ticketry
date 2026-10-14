import { afterEach, describe, expect, it, vi } from "vitest";

import { createBrowserRuntime, initializeStudioRuntime } from "../../../../runtime";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { CurrentWorktreesDocument } from "../../worktrees/generated/currentWorktrees.documents";
import { ModuleVersionControlDocument } from "../../worktrees/generated/moduleVersionControl.documents";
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
  it.each(["worktree", "pipeline"])("refreshes active module checkout summaries after a %s change", (source) => {
    const refetch = vi.spyOn(studioApolloClient(), "refetchQueries").mockResolvedValue([]);
    const invalidator = createWorktreeInvalidator();
    if (source === "worktree") invalidator.record("owner-1");
    else invalidator.recordPipeline("owner-1");
    invalidator.flush();

    const options = refetch.mock.calls[0][0] as { onQueryUpdated: (query: unknown) => unknown };
    const reread = vi.fn();
    options.onQueryUpdated({ queryName: "ModuleVersionControl", variables: { moduleId: "module-1" }, refetch: reread });
    expect(reread).toHaveBeenCalledOnce();
  });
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

  it("refreshes active worktree and module checkout holdings through Apollo on reconnect", async () => {
    const refetch = vi
      .spyOn(studioApolloClient(), "refetchQueries")
      .mockResolvedValue([]);

    await refreshWorktreeHoldings();

    expect(refetch).toHaveBeenCalledWith({
      include: [WorktreeStatusDocument, CurrentWorktreesDocument, ModuleVersionControlDocument, WorktreeRunRecoveryDocument, "ExecutionModuleMergeQueueItems", "ExecutionModuleMergeQueueRuns", "ExecutionModuleMergeQueueAttempts"],
      updateCache: expect.any(Function),
    });
  });
});
