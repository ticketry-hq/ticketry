import { act, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { ModalHost, useModalStore } from "../app/modal";
import { getModuleLinks, seedModuleLinks } from "../features/module-links";
import { loadModules, loadProjects, seedProjects, useStudioStore } from "../features/projects";
import { readAndAdoptResumePoint, watchResumePoint } from "../features/resume-point/controller";
import { observedReceipt, readLocalChoice } from "../features/resume-point/localChoice";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import { useClientStore } from "../state/clientStore";
import { readRecentModule, readTaskSelections, writeRecentModule } from "../state/persistence";
import { projectOpenFixture } from "./projectOpenFixture";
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

const peerRepository = {
  boardModuleFolderPresence: {
    __typename: "BoardModuleFolderPresenceConnection",
    nodes: [{
      __typename: "BoardModuleFolderPresence",
      boardMacId: "office",
      repositoryAddress: "https://git.example.test/team/repo.git",
    }],
  },
};

const boardProject = { id: "project-2", name: "Board project", slug: "board", description: "" };

async function mountBoardResume(readRepository: () => Promise<typeof peerRepository>, readBoardTree?: () => Promise<void>) {
  const http = fixture();
  const local = workItem({ id: "story-local", name: "Local story" });
  const projectId = readBoardTree ? boardProject.id : local.project_id;
  const remote = workItem({ id: "story-board", name: "Board story", parent_id: "module-2", project_id: projectId });
  for (const ticket of [local, remote]) {
    http.tree(ticket.parent_id!, { order: [ticket.id], rootIds: [ticket.id], children: { [ticket.id]: [] } });
  }
  http.workItems([local, remote]);
  mountStudio({
    http,
    selectedTaskId: local.id,
    children: <ModalHost />,
    graphQlExecute: async (document, variables) => {
      switch (documentOperationName(document)) {
        case "LoadResumePoint":
          return { resume_point_setting: {
            __typename: "KeybindingSetting", scope: "person:resume-test", key: "resume_point",
            updated_at: "2026-12-10T12:00:00Z",
            value: {
              projectId, moduleId: "module-2",
              selectedTicketByModule: { "module-2": remote.id },
              activeTabByTicket: { [remote.id]: { kind: "details" } },
            },
          } } as never;
        case "LoadBoardModuleRepositories":
          return await readRepository() as never;
        case "WorkTrackerProjectOpen":
          if ((variables as { projectId: string }).projectId === boardProject.id) {
            return projectOpenFixture(boardProject, [{
              id: "module-2", project_id: boardProject.id, name: "Board module", sequence_id: 2,
              key: "BOARD-2", issue_type: "module", is_archived: false,
            }]).data as never;
          }
          break;
        case "WorkTrackerModuleOpen":
          if ((variables as { moduleId: string }).moduleId === "module-2") await readBoardTree?.();
          break;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  await act(async () => {
    const [projects] = await Promise.all([loadProjects(), loadModules("project-1")]);
    if (readBoardTree) seedProjects([...projects, boardProject]);
    seedModuleLinks([{ id: "resume-fixture", moduleId: "module-1", path: "/tmp/resume-fixture" }]);
    writeRecentModule("module-1");
  });
}

it("[overhaul-997] restores a board-only module and its ticket at startup without asking for a folder", async () => {
  await mountBoardResume(async () => peerRepository);
  await act(async () => {
    useStudioStore.setState({ selectedProjectId: null });
    useClientStore.setState({ selectedModuleId: null, selectedTaskId: null });
    expect(await readAndAdoptResumePoint(() => true)).toBe(true);
  });
  expect(screen.getByTestId("issue-name")).toHaveTextContent("Board story");
  expect(useClientStore.getState().selectedModuleId).toBe("module-2");
  expect(readRecentModule()).toBe("module-2");
  expect(useModalStore.getState().modalStack).toEqual([]);
});

it("[overhaul-998] retries the same board resume after an empty, failed or interrupted repository lookup", async () => {
  let release!: (value: typeof peerRepository) => void;
  const lookup = vi.fn(async () => peerRepository)
    .mockResolvedValueOnce({ boardModuleFolderPresence: { ...peerRepository.boardModuleFolderPresence, nodes: [] } })
    .mockRejectedValueOnce(new Error("Repository lookup failed"))
    .mockImplementationOnce(() => new Promise<typeof peerRepository>((resolve) => { release = resolve; }));
  await mountBoardResume(lookup);
  const expectLocalSelection = () => {
    expect(screen.getByTestId("issue-name")).toHaveTextContent("Local story");
    expect(useClientStore.getState().selectedModuleId).toBe("module-1");
    expect(readRecentModule()).toBe("module-1");
    expect(readTaskSelections()).toEqual({ "module-1": "story-local" });
    expect(useModalStore.getState().modalStack).toEqual([]);
    expect(observedReceipt()).toBeNull();
  };
  await act(async () => { expect(await readAndAdoptResumePoint(() => true)).toBe(false); });
  expectLocalSelection();
  await act(async () => { expect(await readAndAdoptResumePoint(() => true)).toBe(false); });
  expectLocalSelection();

  let current = true;
  const attempt = readAndAdoptResumePoint(() => current);
  await waitFor(() => expect(lookup).toHaveBeenCalledTimes(3));
  current = false;
  await act(async () => {
    release(peerRepository);
    expect(await attempt).toBe(false);
  });
  expectLocalSelection();

  await act(async () => { expect(await readAndAdoptResumePoint(() => true)).toBe(true); });
  expect(screen.getByTestId("issue-name")).toHaveTextContent("Board story");
  expect(observedReceipt()).not.toBeNull();
  expect(useModalStore.getState().modalStack).toEqual([]);
});

it("[overhaul-1000] preserves the current project and ticket until a cross-project resume can open the module", async () => {
  let failRead!: (error: Error) => void;
  let finishRead!: () => void;
  const readTree = vi.fn(async () => {})
    .mockImplementationOnce(() => new Promise<void>((_resolve, reject) => { failRead = reject; }))
    .mockImplementationOnce(() => new Promise<void>((resolve) => { finishRead = resolve; }));
  await mountBoardResume(async () => peerRepository, readTree);
  const attempt = readAndAdoptResumePoint(() => true);
  const expectLocalSelection = () => {
    expect(useStudioStore.getState().selectedProjectId).toBe("project-1");
    expect(useClientStore.getState().selectedModuleId).toBe("module-1");
    expect(screen.getByTestId("issue-name")).toHaveTextContent("Local story");
    expect(readRecentModule()).toBe("module-1");
    expect(readTaskSelections()).toEqual({ "module-1": "story-local" });
    expect(observedReceipt()).toBeNull();
  };
  await waitFor(() => expect(readTree).toHaveBeenCalledOnce());
  expectLocalSelection();
  await act(async () => {
    failRead(new Error("Module tree unavailable"));
    expect(await attempt).toBe(false);
  });
  expectLocalSelection();

  const originalLinks = getModuleLinks();
  act(() => seedModuleLinks([...originalLinks, { id: "board-link", moduleId: "module-2", path: "/tmp/board-fixture" }]));
  const staleFolderAttempt = readAndAdoptResumePoint(() => true);
  await waitFor(() => expect(readTree).toHaveBeenCalledTimes(2));
  await act(async () => {
    seedModuleLinks(originalLinks);
    finishRead();
    expect(await staleFolderAttempt).toBe(false);
  });
  expectLocalSelection();

  await act(async () => { expect(await readAndAdoptResumePoint(() => true)).toBe(true); });
  expect(useStudioStore.getState().selectedProjectId).toBe(boardProject.id);
  expect(useClientStore.getState().selectedModuleId).toBe("module-2");
  expect(screen.getByTestId("issue-name")).toHaveTextContent("Board story");
  expect(observedReceipt()).not.toBeNull();
});
