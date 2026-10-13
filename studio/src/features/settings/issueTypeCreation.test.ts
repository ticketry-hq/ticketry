import { afterEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient, studioApolloClient } from "../../shared/apollo/client";
import { useClientStore } from "../../state/clientStore";
import { installScriptedGraphQlTransport } from "../../test/scriptedGraphQlTransport";
import {
  workflowCatalogAnswer,
  workflowIssueTypeRow,
} from "../../test/workflowCatalogFixture";
import { WorkTrackerProjectOpenDocument } from "../projects";
import { getIssueTypesSnapshot, useSettingsStore } from ".";

afterEach(async () => {
  useSettingsStore.setState({ projectId: null, error: null, loadError: null });
  await resetStudioApolloClient();
});

const story = workflowIssueTypeRow("t1", "Story", 0);
const bug = workflowIssueTypeRow("t2", "Bug", 1);

const issueTypeOnly = ({ transitions: _t, launch_bindings: _l, ...row }: ReturnType<typeof workflowIssueTypeRow>) => row;

function openSettingsOn(...issueTypes: ReturnType<typeof workflowIssueTypeRow>[]) {
  studioApolloClient().writeQuery({
    query: WorkTrackerProjectOpenDocument,
    variables: { projectId: "p1" },
    data: workflowCatalogAnswer([], issueTypes),
  });
  useSettingsStore.setState({ projectId: "p1", error: null });
}

describe("Settings issue-type creation", () => {
  it("returns a committed new type when its catalog refresh fails so retry cannot repeat the create", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn(story);
    transport.answerNext("CreateWorkTrackerIssueType", { create_issue_type: issueTypeOnly(bug) })
      .failNext("WorkTrackerProjectOpen", "worktracker_read_unavailable", "Read unavailable");
    await expect(useSettingsStore.getState().createType({ name: "Bug", level: "task", color: "#888888" }))
      .resolves.toMatchObject({ id: "t2" });
    expect(useClientStore.getState().toasts.at(-1)?.message).toContain("Issue type created.");
    expect(transport.operationNames().filter((name) => name === "CreateWorkTrackerIssueType")).toHaveLength(1);
  });

  it("shows the created type once, as the server's refreshed list, and returns it", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn(story);
    transport
      .answerNext("CreateWorkTrackerIssueType", { create_issue_type: issueTypeOnly(bug) })
      .answerNext("WorkTrackerProjectOpen", workflowCatalogAnswer([], [story, bug]));

    const created = await useSettingsStore
      .getState()
      .createType({ name: "Bug", level: "task", color: "#888888" });

    expect(created).toMatchObject({ id: "t2", name: "Bug" });
    expect(getIssueTypesSnapshot("p1").map((type) => type.id)).toEqual(["t1", "t2"]);
    expect(useSettingsStore.getState().error).toBeNull();
  });

  it("returns null, toasts and records the error when the server refuses the type", async () => {
    const transport = installScriptedGraphQlTransport();
    openSettingsOn(story);
    transport.failNext("CreateWorkTrackerIssueType", "conflict", "Type name already exists");

    const created = await useSettingsStore
      .getState()
      .createType({ name: "Story", level: "task", color: "#888888" });

    expect(created).toBeNull();
    expect(useSettingsStore.getState().error).toBe("409: Type name already exists");
    expect(useClientStore.getState().toasts.at(-1)?.message).toBe("409: Type name already exists");
    expect(getIssueTypesSnapshot("p1").map((type) => type.id)).toEqual(["t1"]);
  });
});
