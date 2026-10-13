import { fireEvent, screen, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";

import { WorktreeSwitcher } from "../features/agents/worktrees/changes/WorktreeSwitcher";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { fixture, mountStudio } from "./seam";

function mountSwitcher() {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  const openTask = vi.fn();
  mountStudio({
    http,
    children: <WorktreeSwitcher moduleId="module-1" selectedTaskId={null} onOpenModule={() => undefined} onOpenTask={openTask} />,
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "CurrentWorktrees") {
        return { worktrees: { __typename: "WorktreesConnection", nodes: [
          { __typename: "Worktrees", id: "run", taskId: "child-1", branch: "run/child-1", ephemeral: true, status: "active", issue: { __typename: "WorktrackerIssue", id: "child-1", name: "Parallel child", sequenceId: 2827 }, project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
          { __typename: "Worktrees", id: "integrated", taskId: "child-2", branch: "run/child-2", ephemeral: true, status: "integrated", issue: { __typename: "WorktrackerIssue", id: "child-2", name: "Merged child", sequenceId: 2828 }, project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
          { __typename: "Worktrees", id: "manual", taskId: "manual-1", branch: "wt/manual-1", ephemeral: false, status: "active", issue: { __typename: "WorktrackerIssue", id: "manual-1", name: "Manual task", sequenceId: 2829 }, project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
        ] } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  return openTask;
}

it("[overhaul-902] identifies a run checkout by its Run badge and child key and opens that child", async () => {
  const openTask = mountSwitcher();
  fireEvent.click(screen.getByRole("button", { name: "Choose checkout" }));
  const run = await screen.findByRole("option", { name: "Open CODING-2827 Parallel child Changes" });
  expect(within(run).getByText("Run")).toBeInTheDocument();
  expect(run).toHaveTextContent("CODING-2827 Parallel child");
  const manual = screen.getByRole("option", { name: "Open CODING-2829 Manual task Changes" });
  expect(within(manual).queryByText("Run")).not.toBeInTheDocument();
  expect(manual).toHaveTextContent("wt/manual-1");
  fireEvent.click(run);
  expect(openTask).toHaveBeenCalledWith("child-1");
});

it("[overhaul-903] retains an integrated run checkout with its cleanup-pending status", async () => {
  mountSwitcher();
  fireEvent.click(screen.getByRole("button", { name: "Choose checkout" }));
  const integrated = await screen.findByRole("option", { name: "Open CODING-2828 Merged child Changes" });
  expect(within(integrated).getByText("Run")).toBeInTheDocument();
  expect(within(integrated).getByText("Integrated · cleanup pending")).toBeInTheDocument();
});
