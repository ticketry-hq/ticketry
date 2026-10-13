import { afterEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient, studioApolloClient } from "../../shared/apollo/client";
import { useClientStore } from "../../state/clientStore";
import { installScriptedGraphQlTransport } from "../../test/scriptedGraphQlTransport";
import {
  projectItemsAnswer,
  workflowCatalogAnswer,
  workflowIssueTypeRow,
  workflowStateRow,
} from "../../test/workflowCatalogFixture";
import { getStatesSnapshot, WorkTrackerProjectOpenDocument } from "../projects";
import { getIssueTypesSnapshot, useSettingsStore } from ".";

afterEach(async () => {
  useSettingsStore.setState({ projectId: null, error: null, loadError: null });
  await resetStudioApolloClient();
});

const story = workflowIssueTypeRow("t1", "Story", 0);
const bug = workflowIssueTypeRow("t2", "Bug", 1);
const todo = workflowStateRow("s1", "Todo", 0);
const review = workflowStateRow("s2", "Review", 1, "started");

const issueTypeOnly = ({ transitions: _t, launch_bindings: _l, ...row }: ReturnType<typeof workflowIssueTypeRow>) => row;

function openSettingsOn(
  states: ReturnType<typeof workflowStateRow>[],
  issueTypes: ReturnType<typeof workflowIssueTypeRow>[],
) {
  studioApolloClient().writeQuery({
    query: WorkTrackerProjectOpenDocument,
    variables: { projectId: "p1" },
    data: workflowCatalogAnswer(states, issueTypes),
  });
  useSettingsStore.setState({ projectId: "p1", error: null });
}

const typeNames = () => getIssueTypesSnapshot("p1").map((type) => type.name);
const stateNames = () => getStatesSnapshot("p1").map((state) => state.name);
const lastToast = () => useClientStore.getState().toasts.at(-1)?.message;
const unavailable = "Catalog read unavailable";

describe("Settings keeps a committed workflow write when only the catalog refresh fails", () => {
  it("keeps a deleted issue type deleted", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([], [story, bug]);
    transport
      .answerNext("DeleteWorkTrackerIssueType", { delete_issue_type: true })
      .failNext("WorkTrackerProjectOpen", "worktracker_read_unavailable", unavailable);

    await useSettingsStore.getState().deleteType("t2");

    expect(transport.operationNames()).toEqual(["DeleteWorkTrackerIssueType", "WorkTrackerProjectOpen"]);
    expect(typeNames()).toEqual(["Story"]);
    const message = `Type deleted. The workflow catalog could not refresh: 422: ${unavailable}`;
    expect(useSettingsStore.getState().error).toBe(message);
    expect(lastToast()).toBe(message);
  });

  it("keeps a renamed issue type renamed", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([], [story, bug]);
    transport
      .answerNext("UpdateWorkTrackerIssueType", { update_issue_type: issueTypeOnly({ ...bug, name: "Defect" }) })
      .failNext("WorkTrackerProjectOpen", "worktracker_read_unavailable", unavailable);

    await useSettingsStore.getState().patchType("t2", { name: "Defect" });

    expect(transport.operationNames()).toEqual(["UpdateWorkTrackerIssueType", "WorkTrackerProjectOpen"]);
    expect(typeNames()).toEqual(["Story", "Defect"]);
    expect(useSettingsStore.getState().error)
      .toBe(`Type saved. The workflow catalog could not refresh: 422: ${unavailable}`);
  });

  it("keeps reordered issue types in their saved order", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([], [story, bug]);
    transport
      .answerNext("ReorderWorkTrackerIssueTypes", {
        reorder_issue_types: [{ ...bug, sort_order: 0 }, { ...story, sort_order: 1 }].map(issueTypeOnly),
      })
      .failNext("WorkTrackerProjectOpen", "worktracker_read_unavailable", unavailable);

    await useSettingsStore.getState().reorderTypes(["t2", "t1"]);

    expect(transport.operationNames()).toEqual(["ReorderWorkTrackerIssueTypes", "WorkTrackerProjectOpen"]);
    expect(typeNames()).toEqual(["Bug", "Story"]);
    expect(getIssueTypesSnapshot("p1").map((type) => type.sort_order)).toEqual([0, 1]);
    expect(useSettingsStore.getState().error)
      .toBe(`Types reordered. The workflow catalog could not refresh: 422: ${unavailable}`);
  });

  it("keeps a renamed state renamed", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([todo, review], []);
    transport
      .answerNext("UpdateWorkTrackerState", { update_state: { ...review, name: "In review" } })
      .failNext("WorkTrackerProjectOpen", "worktracker_read_unavailable", unavailable);

    await useSettingsStore.getState().patchState("s2", { name: "In review" });

    expect(transport.operationNames()).toEqual(["UpdateWorkTrackerState", "WorkTrackerProjectOpen"]);
    expect(stateNames()).toEqual(["Todo", "In review"]);
    expect(useSettingsStore.getState().error)
      .toBe(`State saved. The workflow catalog could not refresh: 422: ${unavailable}`);
  });

  it("keeps a deleted state deleted", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([todo, review], []);
    transport
      .answerNext("DeleteWorkTrackerState", { delete_state: true })
      .failNext("WorkTrackerProjectOpen", "worktracker_read_unavailable", unavailable)
      .answerNext("WorkTrackerWorkItems", projectItemsAnswer(["s1"]));

    await useSettingsStore.getState().deleteState("s2");

    expect(transport.operationNames()).toEqual([
      "DeleteWorkTrackerState",
      "WorkTrackerProjectOpen",
      "WorkTrackerWorkItems",
    ]);
    expect(stateNames()).toEqual(["Todo"]);
    expect(useSettingsStore.getState().error)
      .toBe(`State deleted. The workflow catalog could not refresh: 422: ${unavailable}`);
  });

  it("keeps reordered states in their saved order", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([todo, review], []);
    transport
      .answerNext("ReorderWorkTrackerStates", {
        reorder_states: [{ ...review, sort_order: 0 }, { ...todo, sort_order: 1 }],
      })
      .failNext("WorkTrackerProjectOpen", "worktracker_read_unavailable", unavailable);

    await useSettingsStore.getState().reorderStates(["s2", "s1"]);

    expect(transport.operationNames()).toEqual(["ReorderWorkTrackerStates", "WorkTrackerProjectOpen"]);
    expect(stateNames()).toEqual(["Review", "Todo"]);
    expect(getStatesSnapshot("p1").map((state) => state.sort_order)).toEqual([0, 1]);
    expect(useSettingsStore.getState().error)
      .toBe(`States reordered. The workflow catalog could not refresh: 422: ${unavailable}`);
  });
});

describe("Settings recovery after a workflow write", () => {
  it("retries only the catalog read after a committed delete, never the write", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([], [story, bug]);
    transport
      .answerNext("DeleteWorkTrackerIssueType", { delete_issue_type: true })
      .failNext("WorkTrackerProjectOpen", "worktracker_read_unavailable", unavailable)
      .answerNext("WorkTrackerProjectOpen", workflowCatalogAnswer([], [story]));
    await useSettingsStore.getState().deleteType("t2");

    await useSettingsStore.getState().loadSettings("p1");

    expect(transport.operationNames()).toEqual([
      "DeleteWorkTrackerIssueType",
      "WorkTrackerProjectOpen",
      "WorkTrackerProjectOpen",
    ]);
    expect(typeNames()).toEqual(["Story"]);
    expect(useSettingsStore.getState().loadError).toBeNull();
  });

  it("restores the deleted issue type when the server refuses the delete", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([], [story, bug]);
    transport.failNext("DeleteWorkTrackerIssueType", "conflict", "Type is in use");

    await useSettingsStore.getState().deleteType("t2");

    expect(transport.operationNames()).toEqual(["DeleteWorkTrackerIssueType"]);
    expect(typeNames()).toEqual(["Story", "Bug"]);
    expect(useSettingsStore.getState().error).toBe("409: Type is in use");
    expect(lastToast()).toBe("409: Type is in use");
  });

  it("restores the state's name when the server refuses the rename", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn([todo, review], []);
    transport.failNext("UpdateWorkTrackerState", "conflict", "State name already exists");

    await useSettingsStore.getState().patchState("s2", { name: "Todo" });

    expect(transport.operationNames()).toEqual(["UpdateWorkTrackerState"]);
    expect(stateNames()).toEqual(["Todo", "Review"]);
    expect(useSettingsStore.getState().error).toBe("409: State name already exists");
  });
});
