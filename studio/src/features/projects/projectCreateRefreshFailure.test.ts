import { afterEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient } from "../../shared/apollo/client";
import { useClientStore } from "../../state/clientStore";
import { installScriptedGraphQlTransport } from "../../test/scriptedGraphQlTransport";
import { useStudioStore } from "./store";

afterEach(async () => {
  await resetStudioApolloClient();
});

const unavailable = "Projects read unavailable";
const lastToast = () => useClientStore.getState().toasts.at(-1);
const created = {
  __typename: "WorktrackerProject",
  id: "p2",
  name: "Two",
  slug: "TWO",
  description: "",
};

describe("the project store's create when only the projects refresh fails", () => {
  it("reports the project as created, not as a failed create, and sends it once", async () => {
    const transport = installScriptedGraphQlTransport();
    transport
      .answerNext("CreateWorkTrackerProject", { create_project: created })
      .failNext("WorkTrackerProjects", "worktracker_read_unavailable", unavailable);

    const result = await useStudioStore.getState().createProject({ name: "Two", slug: "TWO" });

    expect(result).toBeNull();
    expect(transport.operationNames()).toEqual(["CreateWorkTrackerProject", "WorkTrackerProjects"]);
    expect(lastToast()).toMatchObject({
      kind: "error",
      message: `Project created. The project list could not refresh: 422: ${unavailable}`,
    });
  });

  it("still reports a refused create as its error", async () => {
    const transport = installScriptedGraphQlTransport();
    transport.failNext("CreateWorkTrackerProject", "conflict", "Slug already exists");

    const result = await useStudioStore.getState().createProject({ name: "Two", slug: "TWO" });

    expect(result).toBeNull();
    expect(transport.operationNames()).toEqual(["CreateWorkTrackerProject"]);
    expect(lastToast()).toMatchObject({ kind: "error", message: "409: Slug already exists" });
  });
});
