import { act, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { seedModuleLinks } from "../features/module-links";
import { loadProjects } from "../features/projects";
import { watchResumePoint } from "../features/resume-point/controller";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { useClientStore } from "../state/clientStore";
import { fixture, mountStudio, workItem } from "./seam";

it("[overhaul-951] adopts the Person's ticket when the window becomes active", async () => {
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
  const visibility = vi.spyOn(document, "visibilityState", "get").mockReturnValue("visible");
  const focus = vi.spyOn(document, "hasFocus").mockImplementation(() => active);
  mountStudio({
    http,
    selectedTaskId: ids[0],
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadResumePoint") {
        reads += 1;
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
    await waitFor(() => expect(useClientStore.getState().selectedTaskId).toBe(ids[1]));
    expect(reads).toBe(1);
    expect(useClientStore.getState().panelLayout).toEqual(previousLayout);
  } finally {
    stop();
    focus.mockRestore();
    visibility.mockRestore();
  }
});
