import { afterEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient } from "../../shared/apollo/client";
import { useClientStore } from "../../state/clientStore";
import { installScriptedGraphQlTransport } from "../../test/scriptedGraphQlTransport";
import { getProjectsSnapshot, seedProjects } from "./queries";
import { useStudioStore } from "./store";

afterEach(async () => {
  useStudioStore.setState({ selectedProjectId: null, error: null });
  useClientStore.getState().selectionClear();
  await resetStudioApolloClient();
});

const one = { id: "p1", name: "One", slug: "ONE", description: "" };
const two = { id: "p2", name: "Two", slug: "TWO", description: "" };
const unavailable = "Projects read unavailable";
const lastToast = () => useClientStore.getState().toasts.at(-1);
const selectedIds = () => [...useClientStore.getState().selection.ids];
const projectIds = () => getProjectsSnapshot().map((project) => project.id);

function openProject(id: string) {
  useStudioStore.setState({ selectedProjectId: id, error: null });
  useClientStore.getState().selectionReplace("backlog", ["t1"]);
}

describe("deleting the open project when only the projects refresh fails", () => {
  it("clears its selection and navigates to the surviving project", async () => {
    const transport = installScriptedGraphQlTransport();
    seedProjects([one, two]);
    openProject("p1");
    transport
      .answerNext("DeleteWorkTrackerProject", { delete_project: true })
      .failNext("WorkTrackerProjects", "worktracker_read_unavailable", unavailable);

    const result = await useStudioStore.getState().deleteProject("p1");

    expect(result).toEqual({ redirect: true, targetId: "p2" });
    expect(projectIds()).toEqual(["p2"]);
    expect(selectedIds()).toEqual([]);
    expect(lastToast()).toMatchObject({
      kind: "error",
      message: `Project deleted. The project list could not refresh: 422: ${unavailable}`,
    });
  });

  it("navigates to the create screen when it was the last project", async () => {
    const transport = installScriptedGraphQlTransport();
    seedProjects([one]);
    openProject("p1");
    transport
      .answerNext("DeleteWorkTrackerProject", { delete_project: true })
      .failNext("WorkTrackerProjects", "worktracker_read_unavailable", unavailable);

    const result = await useStudioStore.getState().deleteProject("p1");

    expect(result).toEqual({ redirect: true, targetId: null });
    expect(projectIds()).toEqual([]);
    expect(selectedIds()).toEqual([]);
  });

  it("retries only the projects read, never the delete", async () => {
    const transport = installScriptedGraphQlTransport();
    seedProjects([one, two]);
    openProject("p1");
    transport
      .answerNext("DeleteWorkTrackerProject", { delete_project: true })
      .failNext("WorkTrackerProjects", "worktracker_read_unavailable", unavailable)
      .answerNext("WorkTrackerProjects", {
        projects: {
          __typename: "WorktrackerProjectConnection",
          nodes: [{ __typename: "WorktrackerProject", ...two, created_at: "2026-10-12T00:00:00Z" }],
        },
      });
    await useStudioStore.getState().deleteProject("p1");

    await useStudioStore.getState().loadProjects();

    expect(transport.operationNames())
      .toEqual(["DeleteWorkTrackerProject", "WorkTrackerProjects", "WorkTrackerProjects"]);
    expect(projectIds()).toEqual(["p2"]);
  });
});

describe("a refused project delete", () => {
  it("keeps the open project, its selection and the error", async () => {
    const transport = installScriptedGraphQlTransport();
    seedProjects([one, two]);
    openProject("p1");
    transport.failNext("DeleteWorkTrackerProject", "storage_unavailable", "Storage unavailable");

    const result = await useStudioStore.getState().deleteProject("p1");

    expect(result).toEqual({ redirect: false, targetId: null });
    expect(transport.operationNames()).toEqual(["DeleteWorkTrackerProject"]);
    expect(projectIds()).toEqual(["p1", "p2"]);
    expect(selectedIds()).toEqual(["t1"]);
    expect(lastToast()).toMatchObject({ kind: "error", message: "503: Storage unavailable" });
  });
});
