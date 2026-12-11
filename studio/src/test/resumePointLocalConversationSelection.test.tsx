import { act, waitFor } from "@testing-library/react";
import { expect, it } from "vitest";
import { TEMP_TASK_ID } from "../features/agents/types";
import { seedModuleLinks } from "../features/module-links";
import { loadProjects } from "../features/projects";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { useClientStore } from "../state/clientStore";
import { readTaskSelections, TASK_SELECTIONS_KEY } from "../state/persistence";
import { fixture, mountStudio, workItem } from "./seam";
import { readStudioWorkspaceTarget } from "../features/workspace-state/studioWorkspaceTarget";
import { readAndAdoptResumePoint } from "../features/resume-point/controller";

const PROJECT = "project-1";
const MODULE = "module-1";
const IDS = ["story-1", "story-2"];
const SCRATCH_BUCKET = `${TEMP_TASK_ID}:${MODULE}`;
const SCRATCH_TARGET = { kind: "terminal", agentRunId: "run-local" } as const;

// A Conversation is local to its Mac: the Resume point never carries it, so
// adopting a point must keep this Mac's own Conversation selection and target.
async function adopt(selectedTicketByModule: Record<string, string>, updatedAt: string) {
  const http = fixture();
  http.tree(MODULE, { order: IDS, rootIds: IDS, children: { "story-1": [], "story-2": [] } });
  http.workItems(IDS.map((id) => workItem({ id, name: id })));
  localStorage.setItem(TASK_SELECTIONS_KEY, JSON.stringify({ [MODULE]: TEMP_TASK_ID }));
  localStorage.setItem("studio.activeWorkspaceByBucket:v2", JSON.stringify({ [SCRATCH_BUCKET]: SCRATCH_TARGET }));
  mountStudio({
    http,
    graphQlExecute: async (document, variables) => documentOperationName(document) === "LoadResumePoint"
      ? { resume_point_setting: {
        __typename: "KeybindingSetting", scope: "person:resume-test", key: "resume_point",
        value: { projectId: PROJECT, moduleId: MODULE, selectedTicketByModule, activeTabByTicket: {} },
        updated_at: updatedAt,
      } } as never
      : http.executeGraphQl(document, variables),
  });
  await act(async () => {
    await loadProjects();
    seedModuleLinks([{ id: "resume-fixture", moduleId: MODULE, path: "/tmp/resume-fixture" }]);
  });
  let adopted = false;
  await act(async () => { adopted = await readAndAdoptResumePoint(() => true); });
  expect(adopted).toBe(true);
}

it("keeps this Mac's Conversation selection when the Resume point names no ticket for its module", async () => {
  await adopt({}, "2026-12-11T09:00:00Z");
  await waitFor(() => expect(useClientStore.getState().selectedTaskId).toBe(TEMP_TASK_ID));
  expect(readTaskSelections()[MODULE]).toBe(TEMP_TASK_ID);
  expect(readStudioWorkspaceTarget(SCRATCH_BUCKET)).toEqual(SCRATCH_TARGET);
  // The Conversation's workspace is keyed by module; no bare `__scratch__`
  // workspace may be created for it.
  expect(useClientStore.getState().workspaces[TEMP_TASK_ID]).toBeUndefined();
});

it("lets a ticket the Resume point names for the module replace the local Conversation selection", async () => {
  await adopt({ [MODULE]: IDS[1] }, "2026-12-11T09:01:00Z");
  await waitFor(() => expect(useClientStore.getState().selectedTaskId).toBe(IDS[1]));
  expect(readTaskSelections()[MODULE]).toBe(IDS[1]);
});
