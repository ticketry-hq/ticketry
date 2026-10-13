import { workItem } from "./seam";
import { issueRow } from "./workItemCacheFixtures";
import { useClientStore } from "../state/clientStore";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { createWorkItemInvalidator } from "../features/agents/status/stream/workItemInvalidation";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { storySprintModuleBoundary } from "./storySprintModuleBoundary";

const invalidator = createWorkItemInvalidator();
afterEach(() => invalidator.cancel());

it("[overhaul-837] keeps a typed idea while a captured Story's membership fact converges the project", async () => {
  const boundary = storySprintModuleBoundary();
  // Hold the project re-read the convergence owes, as a real round trip does.
  let holdProjectReads = false;
  let projectReads = 0;
  let release!: () => void;
  const released = new Promise<void>((resolve) => { release = resolve; });
  boundary.mount({ selectedTaskId: null, graphQlExecute: async (document, variables) => {
    if (documentOperationName(document) === "WorkTrackerProjectOpen") {
      projectReads += 1;
      if (holdProjectReads) await released;
    }
    return boundary.execute(document, variables);
  } });
  await screen.findByRole("treeitem", { name: /Roadmap current story/ });
  const entry = screen.getByRole("textbox", { name: "Capture an idea" });
  fireEvent.change(entry, { target: { value: "Story typed right after a capture" } });
  const readsBefore = projectReads;
  holdProjectReads = true;

  // The capture's own `work_item.changed` fact arrives after the field cleared.
  act(() => {
    invalidator.record({ family: "work_item", workItemId: "roadmap-24", projectId: "project-1", moduleId: "module-1",
      itemKind: "task", removed: false, membershipChanged: true, occurredAt: null });
    invalidator.flush();
  });
  await waitFor(() => expect(projectReads).toBeGreaterThan(readsBefore));
  expect(screen.queryByTestId("empty-project-workspace")).toBeNull();
  expect(screen.getByRole("textbox", { name: "Capture an idea" })).toHaveValue("Story typed right after a capture");

  await act(async () => { release(); await released; });
  await waitFor(() => expect(screen.getByRole("treeitem", { name: /Roadmap current story/ })).toBeVisible());
  expect(screen.getByRole("textbox", { name: "Capture an idea" })).toBe(entry);
  expect(entry).toHaveValue("Story typed right after a capture");
});

it("[overhaul-876] keeps a captured Story identity when its post-create read fails without offering a second create", async () => {
  const boundary = storySprintModuleBoundary();
  let creations = 0;
  let failRefresh = false;
  boundary.mount({ selectedTaskId: null, graphQlExecute: async (document, variables) => {
    const operation = documentOperationName(document);
    if (operation === "CreateWorkTrackerWorkItem") {
      creations += 1;
      failRefresh = true;
      const created = workItem({ id: "created-1", name: "Captured once despite read failure" });
      boundary.http.workItems([...boundary.http.items.values(), created]);
      return { create_work_item: issueRow(created.id, {
        name: created.name, issue_type_id: "story",
        issue_type_record: { __typename: "WorktrackerIssuetype", id: "story", name: "Story", level: "task", color: null, sort_order: 1 },
      }) } as never;
    }
    if (operation === "WorkTrackerModuleOpen" && failRefresh) {
      failRefresh = false;
      throw new Error("List unavailable after commit");
    }
    return boundary.execute(document, variables);
  } });
  await screen.findByRole("treeitem", { name: /Roadmap current story/ });
  const entry = screen.getByRole("textbox", { name: "Capture an idea" });
  fireEvent.change(entry, { target: { value: "Captured once despite read failure" } });
  fireEvent.keyDown(entry, { key: "Enter" });
  await waitFor(() => expect(entry).toHaveValue(""));
  expect(creations).toBe(1);
  expect(useClientStore.getState().toasts.at(-1)?.message).toContain("Work item created.");
  expect([...boundary.http.items.values()].filter((item) => item.name === "Captured once despite read failure")).toHaveLength(1);
  fireEvent.keyDown(entry, { key: "Enter" });
  expect(creations).toBe(1);
});
