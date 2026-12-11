import { fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";

import { WorktreeBlock } from "../features/agents/worktrees";
import { WorktreeSwitcher } from "../features/agents/worktrees/changes/WorktreeSwitcher";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { EDITION } from "../shared/config/edition";
import { fixture, mountStudio } from "./seam";

it.each(["active", "conflict", "integrated"])("[overhaul-904] Pocock hides retained %s run checkouts and preserves manual worktrees", async (state) => {
  expect(EDITION).toBe("pocock");
  const onOpenTask = vi.fn();
  let listingFilter: unknown;
  const discardedTasks: string[] = [];
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  mountStudio({
    http,
    children: <>
      <WorktreeBlock taskId="child-1" moduleId="module-1" />
      <WorktreeBlock taskId="manual-1" moduleId="module-1" />
      <WorktreeSwitcher moduleId="module-1" selectedTaskId={null}
        onOpenModule={() => undefined} onOpenTask={onOpenTask} />
    </>,
    graphQlExecute: async (document, variables) => {
      const operation = documentOperationName(document);
      const input = variables as Record<string, unknown>;
      if (operation === "WorktreeStatus") return { worktree_status: {
        __typename: "WorktreeStatusView", kind: "worktree", task_id: String(input.taskId),
        top_level_task_id: String(input.taskId), is_shared: false,
        branch: input.taskId === "manual-1" ? "wt/manual-1" : "run/child-1", base_branch: "main", base_commit: "0123456789abcdef",
        path: input.taskId === "manual-1" ? "/checkouts/manual-1" : "/checkouts/run-child-1",
        state: input.taskId === "manual-1" ? "active" : state, ephemeral: input.taskId !== "manual-1",
        clean: false, dirty: true, ahead: 1, behind: 0, conflict: state == "conflict" && input.taskId !== "manual-1",
        checkout_present: true, adopted_from_t3: false, reason: "Work after integration",
      } } as never;
      if (operation === "WorktreeDiscard") {
        discardedTasks.push(String(input.taskId));
        return { worktree_discard: { removed: true, reason: null, status: {
          __typename: "WorktreeStatusView", kind: "none", task_id: String(input.taskId),
          top_level_task_id: String(input.taskId), is_shared: false, ephemeral: false,
          branch: null, base_branch: null, base_commit: null, path: null, state: null,
          clean: null, dirty: null, ahead: null, behind: null, conflict: null,
          checkout_present: false, adopted_from_t3: false, reason: null,
        } } } as never;
      }
      if (operation === "CurrentWorktrees") {
        listingFilter = input.editionFilter;
        return { worktrees: { __typename: "WorktreesConnection", nodes: [
        { __typename: "Worktrees", id: "run", taskId: "child-1", branch: "run/child-1", ephemeral: true,
          status: state, issue: { __typename: "WorktrackerIssue", id: "child-1", name: "Merged child", sequenceId: 2827 },
          project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
        { __typename: "Worktrees", id: "manual", taskId: "manual-1", branch: "wt/manual-1", ephemeral: false,
          status: "active", issue: { __typename: "WorktrackerIssue", id: "manual-1", name: "Manual task", sequenceId: 2829 },
          project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
      ] } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });

  await screen.findByText("wt/manual-1");
  await waitFor(() => expect(screen.queryByText("run/child-1")).toBeNull());
  expect(screen.getAllByRole("button", { name: "Show worktree details" })).toHaveLength(1);
  fireEvent.click(screen.getByRole("button", { name: "Show worktree details" }));
  expect(await screen.findByRole("button", { name: "Discard" })).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Discard" }));
  expect(screen.getByRole("button", { name: "Yes, discard" })).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  fireEvent.click(screen.getByRole("button", { name: "Hide worktree details" }));
  fireEvent.click(screen.getByRole("button", { name: "Choose checkout" }));
  const manual = await screen.findByRole("option", { name: "Open CODING-2829 Manual task Changes" });
  expect(screen.queryByRole("option", { name: "Open CODING-2827 Merged child Changes" })).toBeNull();
  expect(screen.getAllByRole("option")).toHaveLength(2);
  expect(listingFilter).toEqual({ ephemeral: { eq: false } });
  fireEvent.click(manual);
  expect(onOpenTask).toHaveBeenCalledWith("manual-1");
  expect(discardedTasks).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: "Show worktree details" }));
  fireEvent.click(screen.getByRole("button", { name: "Discard" }));
  fireEvent.click(screen.getByRole("button", { name: "Yes, discard" }));
  await screen.findByRole("button", { name: "+ Worktree" });
  expect(discardedTasks).toEqual(["manual-1"]);
});
