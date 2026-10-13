import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { useStudioStore } from "../features/projects";
import { clearStorySprintFilter } from "../features/work-items";
import { projectOpenFixture } from "./projectOpenFixture";
import { storySprintModuleBoundary } from "./storySprintModuleBoundary";

const EMPTY_ARCHIVE = { modules: {
  __typename: "WorktrackerIssueConnection", nodes: [], pageInfo: { __typename: "PageInfo", hasNextPage: false },
  paginationInfo: { __typename: "PaginationInfo", total: 0 },
} };

/** Project 2's own collection, read once the active module service is back. */
function project2Open() {
  return projectOpenFixture({ id: "project-2", name: "Second", slug: "SECOND", description: "", manual_module_order: true }, [{
    id: "module-atlas", name: "Atlas", project_id: "project-2", sequence_id: 1, key: "SECOND-1", is_archived: false, issue_type: "module",
  }]).data as never;
}

function projectOpenReads(boundary: ReturnType<typeof storySprintModuleBoundary>, projectId: string) {
  return boundary.calls.filter(({ operation, variables }) => operation === "WorkTrackerProjectOpen"
    && (variables as { projectId: string }).projectId === projectId).length;
}

async function openManagerOnProject2() {
  fireEvent.click(await screen.findByRole("button", { name: "Open Module Manager" }));
  await act(async () => {
    clearStorySprintFilter("project-2");
    await useStudioStore.getState().selectProject("project-2");
  });
}

it("[overhaul-851] shows a failed active module read as unavailable with its own Retry that eligibility and archive Retry cannot substitute, and recovers through it", async () => {
  const boundary = storySprintModuleBoundary();
  let activeOnline = false;
  let archiveOnline = false;
  boundary.mount({ shell: true, selectedTaskId: null, graphQlExecute: async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "WorkTrackerProjectOpen" && (variables as { projectId: string }).projectId === "project-2") {
      boundary.calls.push({ operation, variables });
      if (!activeOnline) throw new Error("Active modules offline");
      return project2Open();
    }
    if (operation === "ModuleManagerArchivedModules") {
      if (!archiveOnline) throw new Error("Archive offline");
      return EMPTY_ARCHIVE as never;
    }
    return boundary.execute(document, variables);
  } });
  await openManagerOnProject2();
  const manager = screen.getByRole("region", { name: "Module Manager" });
  expect(await within(manager).findByText("Active modules offline")).toBeVisible();
  expect(within(manager).queryByText(/Loading module eligibility/)).toBeNull();
  expect(within(manager).getByRole("region", { name: "Open" })).toHaveTextContent("Active modules unavailable");
  expect(within(manager).getByRole("region", { name: "Open" })).not.toHaveTextContent("No modules");
  expect(within(manager).queryByRole("button", { name: "Retry module eligibility" })).toBeNull();

  const failedReads = projectOpenReads(boundary, "project-2");
  archiveOnline = true;
  fireEvent.click(await within(manager).findByRole("button", { name: "Retry archived modules" }));
  await waitFor(() => expect(within(manager).queryByRole("button", { name: "Retry archived modules" })).toBeNull());
  expect(projectOpenReads(boundary, "project-2")).toBe(failedReads);
  expect(within(manager).getByText("Active modules offline")).toBeVisible();

  activeOnline = true;
  fireEvent.click(within(manager).getByRole("button", { name: "Retry active modules" }));
  await waitFor(() => expect(within(manager).queryByText("Active modules offline")).toBeNull());
  expect(projectOpenReads(boundary, "project-2")).toBeGreaterThan(failedReads);
  expect(await within(manager).findByRole("button", { name: "Inspect Atlas" })).toBeVisible();
  expect(within(manager).queryByRole("button", { name: "Retry active modules" })).toBeNull();
  expect(within(manager).queryByText("Active modules unavailable")).toBeNull();
}, 20000);

it("[overhaul-852] keeps a project-2 active module retry that fails after a switch to uncached project 3 from reaching project 3, and project 2 reads afresh on return", async () => {
  const boundary = storySprintModuleBoundary();
  let mode: "offline" | "retrying" | "online" = "offline";
  let settleRetry!: () => void;
  const retrySettled = new Promise<void>((resolve) => { settleRetry = resolve; });
  let releaseProject3!: () => void;
  const project3Released = new Promise<void>((resolve) => { releaseProject3 = resolve; });
  boundary.mount({ shell: true, selectedTaskId: null, graphQlExecute: async (document, variables) => {
    const operation = documentOperationName(document);
    const projectId = (variables as { projectId?: string }).projectId;
    if (operation === "WorkTrackerProjectOpen" && projectId === "project-2") {
      boundary.calls.push({ operation, variables });
      if (mode === "offline") throw new Error("Active modules offline");
      if (mode === "retrying") { await retrySettled; throw new Error("Active modules still offline"); }
      return project2Open();
    }
    if (operation === "WorkTrackerProjectOpen" && projectId === "project-3") {
      await project3Released;
      return projectOpenFixture({ id: "project-3", name: "Third", slug: "THIRD", description: "", manual_module_order: true }, [{
        id: "module-borealis", name: "Borealis", project_id: "project-3", sequence_id: 1, key: "THIRD-1", is_archived: false, issue_type: "module",
      }]).data as never;
    }
    if (operation === "ModuleManagerArchivedModules") return EMPTY_ARCHIVE as never;
    return boundary.execute(document, variables);
  } });
  await openManagerOnProject2();
  let manager = screen.getByRole("region", { name: "Module Manager" });
  expect(await within(manager).findByText("Active modules offline")).toBeVisible();

  mode = "retrying";
  const failedReads = projectOpenReads(boundary, "project-2");
  fireEvent.click(within(manager).getByRole("button", { name: "Retry active modules" }));
  await waitFor(() => expect(projectOpenReads(boundary, "project-2")).toBeGreaterThan(failedReads));
  expect(within(manager).queryByText("Active modules offline")).toBeNull();
  expect(within(manager).queryByRole("button", { name: "Retry active modules" })).toBeNull();

  await act(async () => {
    clearStorySprintFilter("project-3");
    void useStudioStore.getState().selectProject("project-3");
  });
  await act(async () => { settleRetry(); await retrySettled; });
  manager = screen.getByRole("region", { name: "Module Manager" });
  expect(within(manager).queryByText(/Active modules (still )?offline/)).toBeNull();
  expect(within(manager).queryByRole("button", { name: "Retry active modules" })).toBeNull();
  expect(within(manager).queryByText("Active modules unavailable")).toBeNull();
  await act(async () => { releaseProject3(); await project3Released; });
  expect(await within(manager).findByRole("button", { name: "Inspect Borealis" })).toBeVisible();
  expect(within(manager).queryByText(/Active modules (still )?offline/)).toBeNull();

  mode = "online";
  await act(async () => { await useStudioStore.getState().selectProject("project-2"); });
  manager = screen.getByRole("region", { name: "Module Manager" });
  expect(await within(manager).findByRole("button", { name: "Inspect Atlas" })).toBeVisible();
  expect(within(manager).queryByText(/Active modules (still )?offline/)).toBeNull();
  expect(within(manager).queryByRole("button", { name: "Retry active modules" })).toBeNull();
}, 20000);
