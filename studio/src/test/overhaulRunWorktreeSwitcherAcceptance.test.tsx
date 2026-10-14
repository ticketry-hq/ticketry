import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";

import { WorktreeSwitcher } from "../features/agents/worktrees/changes/WorktreeSwitcher";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { ModuleVersionControlDocument } from "../features/agents/worktrees/generated/moduleVersionControl.documents";
import { studioApolloClient } from "../shared/apollo/client";
import { fixture, mountStudio } from "./seam";

function mountSwitcher(status = { available: true, dirty: false, reason: null as string | null }) {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  const openTask = vi.fn();
  mountStudio({
    http,
    children: <WorktreeSwitcher moduleId="module-1" selectedTaskId={null} onOpenModule={() => undefined} onOpenTask={openTask} />,
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "CurrentWorktrees") {
        expect(variables).toEqual({ moduleId: "module-1", editionFilter: {} });
        return { worktrees: { __typename: "WorktreesConnection", nodes: [
          { __typename: "Worktrees", id: "run", taskId: "child-1", branch: "run/child-1", ephemeral: true, status: "active", issue: { __typename: "WorktrackerIssue", id: "child-1", name: "Parallel child", sequenceId: 2827 }, project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
          { __typename: "Worktrees", id: "integrated", taskId: "child-2", branch: "run/child-2", ephemeral: true, status: "integrated", issue: { __typename: "WorktrackerIssue", id: "child-2", name: "Merged child", sequenceId: 2828 }, project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
          { __typename: "Worktrees", id: "manual", taskId: "manual-1", branch: "wt/manual-1", ephemeral: false, status: "active", issue: { __typename: "WorktrackerIssue", id: "manual-1", name: "Manual task", sequenceId: 2829 }, project: { __typename: "WorktrackerProject", id: "run-project", slug: "CODING" } },
        ] } } as never;
      }
      if (documentOperationName(document) === "ModuleVersionControl") {
        return { module_version_control: {
          __typename: "ModuleVersionControlView", module_id: "module-1", worktrees_truncated: false,
          checkout: { __typename: "ModuleCheckoutChangesView", available: true, reason: null,
            branch: "main", default_branch: "main", committed_count: 0, pull_request_creation_eligible: false,
            baseline: "main", baseline_kind: "upstream", clean: true, dirty: false, unpushed_count: 0,
            truncated: false, files: [], insertions: 0, deletions: 0 },
          worktrees: [{ __typename: "CurrentWorktreeView", kind: "task", task_id: "child-2",
            task_key: "CODING-2828", task_name: "Merged child", branch: "run/child-2",
            clean: !status.dirty, unpushed_count: 1, pull_request_state: "none", ...status }],
        } } as never;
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

it("[overhaul-903] refreshes integrated checkout retention after dirty work, later commits and unavailability", async () => {
  const status = { available: true, dirty: false, reason: null as string | null };
  mountSwitcher(status);
  await act(async () => {
    await studioApolloClient().query({ query: ModuleVersionControlDocument, variables: { moduleId: "module-1" } });
  });
  fireEvent.click(screen.getByRole("button", { name: "Choose checkout" }));
  const integrated = await screen.findByRole("option", { name: "Open CODING-2828 Merged child Changes" });
  expect(within(integrated).getByText("Run")).toBeInTheDocument();
  expect(within(integrated).getByText("Integrated · cleanup pending")).toBeInTheDocument();
  status.dirty = true;
  status.reason = "Work after integration";
  await act(async () => {
    await studioApolloClient().query({ query: ModuleVersionControlDocument,
      variables: { moduleId: "module-1" }, fetchPolicy: "network-only" });
  });
  await waitFor(() => expect(integrated).toHaveTextContent("Work after integration"));
  expect(integrated).not.toHaveTextContent("cleanup pending");
  // A committed tip beyond the integrated range remains retained even once clean.
  status.dirty = false;
  await act(async () => {
    await studioApolloClient().query({ query: ModuleVersionControlDocument,
      variables: { moduleId: "module-1" }, fetchPolicy: "network-only" });
  });
  expect(integrated).toHaveTextContent("Work after integration");
  status.reason = "Integration evidence unavailable";
  await act(async () => {
    await studioApolloClient().query({ query: ModuleVersionControlDocument,
      variables: { moduleId: "module-1" }, fetchPolicy: "network-only" });
  });
  await waitFor(() => expect(integrated).toHaveTextContent("Integration evidence unavailable"));
  expect(integrated).not.toHaveTextContent("cleanup pending");
  status.available = false;
  status.reason = "Checkout unavailable";
  await waitFor(() => expect(integrated).toHaveTextContent("Checkout unavailable"), { timeout: 4000 });
  expect(integrated).not.toHaveTextContent("cleanup pending");
});
