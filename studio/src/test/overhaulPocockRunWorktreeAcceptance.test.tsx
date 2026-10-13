import { fireEvent, screen, within } from "@testing-library/react";
import { expect, it } from "vitest";

import { WorktreeBlock } from "../features/agents/worktrees";
import { WorktreeSwitcher } from "../features/agents/worktrees/changes/WorktreeSwitcher";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { EDITION } from "../shared/config/edition";
import { fixture, mountStudio } from "./seam";

it("[overhaul-904] Pocock omits run-worktree copy and badges even when run rows exist", async () => {
  expect(EDITION).toBe("pocock");
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  mountStudio({
    http,
    children: <>
      <WorktreeBlock taskId="child-1" moduleId="module-1" />
      <WorktreeSwitcher moduleId="module-1" selectedTaskId={null}
        onOpenModule={() => undefined} onOpenTask={() => undefined} />
    </>,
    graphQlExecute: async (document, variables) => {
      const operation = documentOperationName(document);
      if (operation === "WorktreeStatus") return { worktree_status: {
        __typename: "WorktreeStatusView", kind: "worktree", task_id: "child-1",
        top_level_task_id: "child-1", is_shared: false,
        branch: "run/child-1", base_branch: "main", base_commit: "0123456789abcdef",
        path: "/checkouts/run-child-1", state: "integrated", ephemeral: true,
        clean: false, dirty: true, ahead: 1, behind: 0, conflict: false,
        checkout_present: true, reason: "Work after integration",
      } } as never;
      if (operation === "CurrentWorktrees") return { worktrees: { __typename: "WorktreesConnection", nodes: [
        { __typename: "Worktrees", id: "run", taskId: "child-1", branch: "run/child-1", ephemeral: true,
          status: "integrated", issue: { __typename: "WorktrackerIssue", id: "child-1", name: "Merged child", sequenceId: 2827 },
          project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
      ] } } as never;
      return http.executeGraphQl(document, variables);
    },
  });

  await screen.findByText("run/child-1");
  fireEvent.click(screen.getByRole("button", { name: "Show worktree details" }));
  const details = await screen.findByTestId("worktree-details");
  expect(within(details).getByText("Completion keeps the worktree")).toBeVisible();
  expect(within(details).queryByText(/base main@/)).toBeNull();
  expect(within(details).queryByText("Parallel run worktree")).toBeNull();
  expect(within(details).queryByText("Work after integration")).toBeNull();
  expect(within(details).queryByText("Removed after its Merge step integrates")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Choose checkout" }));
  const row = await screen.findByRole("option", { name: "Open CODING-2827 Merged child Changes" });
  expect(within(row).queryByText("Run")).toBeNull();
  expect(screen.queryByText("Parallel run worktree")).toBeNull();
  expect(screen.queryByText("Integrated · cleanup pending")).toBeNull();
  expect(screen.queryByText("Work after integration")).toBeNull();
  expect(screen.queryByText("Removed after its Merge step integrates")).toBeNull();
});
