import { act, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { seedModuleLinks } from "../features/module-links";
import { loadProjects } from "../features/projects";
import { watchResumePoint } from "../features/resume-point/controller";
import { readLocalChoice } from "../features/resume-point/localChoice";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { useClientStore } from "../state/clientStore";
import { fixture, mountStudio, workItem } from "./seam";

it("[overhaul-951] adopts the Person's ticket on activation despite a read-only workspace update", async () => {
  const http = fixture();
  const ids = ["story-1", "story-2"];
  const project = "project-1";
  const module = "module-1";
  http.tree(module, {
    order: ids, rootIds: ids, children: { "story-1": [], "story-2": [] },
  });
  http.workItems(ids.map((id) => workItem({ id, name: id })));
  let active = false;
  let reads = 0;
  let saved: unknown;
  let finishRead!: () => void;
  const heldRead = new Promise<void>((resolve) => { finishRead = resolve; });
  const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  const focus = vi.spyOn(document, "hasFocus").mockImplementation(() => active);
  mountStudio({
    http,
    selectedTaskId: ids[0],
    graphQlExecute: async (document, variables) => {
      const operation = documentOperationName(document);
      if (operation === "LoadResumePoint") {
        reads += 1;
        await heldRead;
        return { resume_point_setting: {
          __typename: "KeybindingSetting", scope: "person:resume-test", key: "resume_point",
          value: {
            projectId: project, moduleId: module,
            selectedTicketByModule: { [module]: ids[1] },
            activeTabByTicket: { "story-2": { kind: "details" } },
          },
          updated_at: "2026-12-10T12:00:00Z",
        } } as never;
      }
      if (operation === "UpdateResumePoint") {
        saved = (variables as { value: unknown }).value;
        return { update_resume_point_setting: {
          __typename: "KeybindingSetting", scope: "person:resume-test", key: "resume_point",
          value: saved, updated_at: "2026-12-10T12:00:01Z",
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  await act(async () => {
    await loadProjects();
    seedModuleLinks([{ id: "resume-fixture", moduleId: module, path: "/tmp/resume-fixture" }]);
  });
  const previousLayout = useClientStore.getState().panelLayout;
  const stop = watchResumePoint();
  try {
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    expect(reads).toBe(0);
    expect(useClientStore.getState().selectedTaskId).toBe(ids[0]);

    active = true;
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    await waitFor(() => expect(reads).toBe(1));
    await act(async () => {
      useClientStore.getState().invalidateWorkspaceIntent(ids[0]);
    });
    expect(readLocalChoice()).toBeNull();
    await act(async () => { finishRead(); });
    await waitFor(() => expect(useClientStore.getState().selectedTaskId).toBe(ids[1]));
    expect(reads).toBe(1);
    expect(useClientStore.getState().panelLayout).toEqual(previousLayout);
    expect(saved).toBeUndefined();

    await act(async () => { useClientStore.getState().selectTask(ids[0]); });
    await waitFor(() => expect(saved).toMatchObject({ selectedTicketByModule: { [module]: ids[0] } }));
  } finally {
    stop();
    finishRead();
    focus.mockRestore();
    visibility.mockRestore();
  }
});
