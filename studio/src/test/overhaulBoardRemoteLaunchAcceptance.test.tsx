import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { expect, it, vi } from "vitest";

import { RunItemAction } from "../app/shell/ticket-workspace/selected-ticket/details/NormalRunAction";
import { useAgentStatusStore } from "../features/agents/status/testStore";
import type { RunRecord } from "../features/agents/status";
import type { BoardRunDestination } from "../features/board-sharing/boardRunDestinations";
import { BoardSharingConnection } from "../features/board-sharing/boardSharingState";
import { launchOnBoardMac } from "../features/board-sharing/remoteRunLaunch";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import type { BoardSharingRuntime, BoardSharingStatus, LaunchOnBoardMacAnswer } from "../runtime/boardSharing";
import type { WorkItem } from "../shared/api/types";
import { studioApolloClient } from "../shared/apollo/client";
import { useClientStore } from "../state/clientStore";
import { fixture, mountStudio } from "./seam";

it("[overhaul-963] reuses an uncertain launch identity from the menu or Retry until a definitive result", async () => {
  const available: BoardSharingStatus = {
    enabled: true,
    localMacId: "home",
    readiness: {
      kind: "available",
      macs: [
        { linkId: "office-link", boardMacId: "office", name: "Office Mac", missing: [], board: "reachable" },
        { linkId: "travel-link", boardMacId: "travel", name: "Travel Mac", missing: [], board: "reachable" },
      ],
    },
    peers: {
      office: { kind: "in-step", acceptsRemoteLaunches: true },
      travel: { kind: "in-step", acceptsRemoteLaunches: false },
    },
  };
  let emit: (state: BoardSharingStatus) => void = () => {};
  const launchOnMac = vi.fn<NonNullable<BoardSharingRuntime["launchOnMac"]>>()
    .mockRejectedValueOnce(new Error("the return stream closed"))
    .mockResolvedValueOnce({ kind: "refused", code: "remote_launch_peer_unavailable", macName: "Office Mac" })
    .mockResolvedValueOnce({ kind: "refused", code: "provider_sign_in_unavailable", macName: "Office Mac" })
    .mockResolvedValueOnce({ kind: "launched", runId: "requested-run", host: "t3_thread" });
  const runtime: BoardSharingRuntime = {
    subscribe(listener) {
      emit = listener;
      listener(available);
      return () => {};
    },
    launchOnMac,
    activate: async () => {},
    previewJoin: async () => ({ people: [] }),
    join: async () => ({ backupPath: "unused" }),
    leave: async () => {},
  };
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  const task = { id: "story-1", project_id: "project-1" } as WorkItem;
  mountStudio({
    http,
    boardSharing: runtime,
    children: (
      <>
        <BoardSharingConnection />
        <RunItemAction task={task} moduleId="module-1" registerShortcut={false} />
      </>
    ),
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadBoardModuleRepositories") {
        return { boardModuleFolderPresence: {
          __typename: "BoardModuleFolderPresenceConnection",
          nodes: [
            { __typename: "BoardModuleFolderPresence", boardMacId: "office", repositoryAddress: null },
            { __typename: "BoardModuleFolderPresence", boardMacId: "travel", repositoryAddress: null },
          ],
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  const caret = await screen.findByRole("button", { name: "Choose where to run" });
  fireEvent.keyDown(caret, { key: "ArrowDown" });
  expect(screen.getByRole("menuitem", { name: "Run in terminal (default)" })).toBeVisible();
  const travel = screen.getByRole("menuitem", { name: "Run on Travel Mac" });
  expect(travel).toHaveAttribute("aria-disabled", "true");
  expect(travel).toHaveAccessibleDescription(
    "Travel Mac doesn’t accept launches. Turn on Accept launches from other machines in Settings on Travel Mac.",
  );
  const office = screen.getByRole("menuitem", { name: "Run on Office Mac" });
  office.focus();
  fireEvent.keyDown(office, { key: "Enter" });
  await waitFor(() => expect(launchOnMac).toHaveBeenCalledTimes(1));
  const original = launchOnMac.mock.calls[0]![0];
  expect(original).toMatchObject({ boardMacId: "office", issueId: "story-1" });
  expect(original.requestId).toMatch(/^[0-9a-f-]{36}$/);

  await waitFor(() => expect(useClientStore.getState().toasts.at(-1)?.message).toContain("Couldn’t confirm the launch on Office Mac"));
  // A new Studio process reads the persisted request after losing its Apollo holding.
  const cache = studioApolloClient().cache;
  act(() => cache.evict({ id: cache.identify({
    __typename: "TicketryLocalState", id: "board-remote-launch-operations",
  }) }));
  fireEvent.keyDown(caret, { key: "ArrowDown" });
  fireEvent.click(screen.getByRole("menuitem", { name: "Run on Office Mac" }));
  await waitFor(() => expect(launchOnMac).toHaveBeenCalledTimes(2));
  expect(launchOnMac.mock.calls[1]![0]).toEqual(original);
  await waitFor(() => expect(useClientStore.getState().toasts.at(-1)?.message).toContain("couldn’t connect to Office Mac"));
  const toast = useClientStore.getState().toasts.at(-1)!;
  expect(toast.message).toContain("Couldn’t confirm the launch on Office Mac");
  act(() => toast.actions?.[0]?.run());
  await waitFor(() => expect(launchOnMac).toHaveBeenCalledTimes(3));
  expect(launchOnMac.mock.calls[2]![0]).toEqual(original);
  await waitFor(() => expect(useClientStore.getState().toasts.at(-1)?.message).toContain("Sign in to the agent provider on Office Mac"));
  act(() => useClientStore.setState({ selectedTaskId: task.id }));
  fireEvent.keyDown(caret, { key: "ArrowDown" });
  fireEvent.click(screen.getByRole("menuitem", { name: "Run on Office Mac" }));
  await waitFor(() => expect(useClientStore.getState().toasts.at(-1)?.message).toContain("Agent run started on Office Mac"));
  expect(launchOnMac.mock.calls[3]![0].requestId).not.toBe(original.requestId);
  const observed = (sourceRunId: string): RunRecord => ({
    agent_run_id: `board:office:${sourceRunId}`, project_id: task.project_id, task_id: task.id,
    module_id: "module-1", scope: "task", host: "t3_thread", state: "working",
    updated_at: "2026-12-10T01:00:00Z",
    board_location: {
      mac_id: "office", mac_name: "Office Mac", person_id: null, person_name: null,
      source_run_id: sourceRunId, remote: true, last_known: false,
      t3_environment_id: null, t3_thread_id: null,
    },
  });
  act(() => useAgentStatusStore.getState().upsertRun(observed("another-run")));
  expect(useClientStore.getState().workspaces[task.id]?.activeChatRunId).not.toBe("board:office:another-run");
  act(() => useAgentStatusStore.getState().upsertRun(observed("requested-run")));
  expect(useClientStore.getState().workspaces[task.id]?.activeChatRunId).toBe("board:office:requested-run");

  launchOnMac.mockRejectedValueOnce(new Error("another lost reply"))
    .mockResolvedValueOnce({ kind: "launched", runId: "finished-run", host: "t3_thread" });
  const chooseOffice = () => {
    fireEvent.keyDown(caret, { key: "ArrowDown" });
    fireEvent.click(screen.getByRole("menuitem", { name: "Run on Office Mac" }));
  };
  chooseOffice();
  await waitFor(() => expect(useClientStore.getState().toasts.at(-1)?.message).toContain("Couldn’t confirm the launch on Office Mac"));
  act(() => useAgentStatusStore.getState().upsertRun({ ...observed("finished-run"), state: "exited" }));
  chooseOffice();
  await waitFor(() => expect(useClientStore.getState().toasts.at(-1)?.message).toBe("Launch confirmed on Office Mac."));
  expect(launchOnMac.mock.calls[5]![0]).toEqual(launchOnMac.mock.calls[4]![0]);
  expect(useClientStore.getState().workspaces[task.id]?.activeChatRunId).toBe("board:office:requested-run");

  act(() => emit({ ...available, peers: { ...available.peers, office: { kind: "unreachable", acceptsRemoteLaunches: true } } }));
  // Every Board Mac stays listed: the caret remains and names why Office Mac can't take the run.
  fireEvent.keyDown(screen.getByRole("button", { name: "Choose where to run" }), { key: "ArrowDown" });
  expect(screen.getByRole("menuitem", { name: "Run on Office Mac" })).toHaveAttribute("aria-disabled", "true");
  expect(screen.getByRole("menuitem", { name: "Run on Office Mac" }))
    .toHaveAccessibleDescription("Office Mac is unreachable. Check that Ticketry is running there.");
});

it("says a ticket has not synced to the chosen Mac yet, and Retry repeats the same request", async () => {
  const launchOnMac = vi.fn<NonNullable<BoardSharingRuntime["launchOnMac"]>>()
    .mockResolvedValueOnce({ kind: "refused", code: "task_not_found", macName: "Office Mac" })
    .mockResolvedValueOnce({ kind: "launched", runId: "synced-run", host: "t3_thread" });
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  mountStudio({
    http,
    boardSharing: {
      subscribe: () => () => {},
      launchOnMac,
      activate: async () => {},
      previewJoin: async () => ({ people: [] }),
      join: async () => ({ backupPath: "unused" }),
      leave: async () => {},
    },
    children: null,
  });
  const destination = { macId: "office", name: "Office Mac" } as BoardRunDestination;
  const launch = (retryId?: string) => launchOnBoardMac(
    "unsynced-story", destination, (requestId) => { void launch(requestId); }, retryId,
  );
  await act(async () => { await launch(); });
  const refused = useClientStore.getState().toasts.at(-1)!;
  expect(refused.message).toBe("This ticket hasn’t synced to Office Mac yet.");
  expect(refused.actions?.map((action) => action.label)).toEqual(["Retry"]);

  act(() => refused.actions?.[0]?.run());
  await waitFor(() => expect(launchOnMac).toHaveBeenCalledTimes(2));
  expect(launchOnMac.mock.calls[1]![0]).toEqual(launchOnMac.mock.calls[0]![0]);
  await waitFor(() => expect(useClientStore.getState().toasts.at(-1)?.message).toBe("Launch confirmed on Office Mac."));
});

it("enables Run on only for a Mac that has the Module folder and accepts launches, naming the missing folder", async () => {
  const mac = (id: string, name: string) =>
    ({ linkId: `${id}-link`, boardMacId: id, name, missing: [], board: "reachable" as const });
  const runtime: BoardSharingRuntime = {
    subscribe(listener) {
      listener({
        enabled: true,
        localMacId: "home",
        readiness: { kind: "available", macs: [mac("office", "Office Mac"), mac("studio", "Studio Mac")] },
        peers: {
          office: { kind: "in-step", acceptsRemoteLaunches: true },
          studio: { kind: "in-step", acceptsRemoteLaunches: true },
        },
      });
      return () => {};
    },
    launchOnMac: vi.fn(),
    activate: async () => {},
    previewJoin: async () => ({ people: [] }),
    join: async () => ({ backupPath: "unused" }),
    leave: async () => {},
  };
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  mountStudio({
    http,
    boardSharing: runtime,
    children: (
      <>
        <BoardSharingConnection />
        <RunItemAction task={{ id: "story-1", project_id: "project-1" } as WorkItem} moduleId="module-1" registerShortcut={false} />
      </>
    ),
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadBoardModuleRepositories") {
        // Studio Mac accepts launches but has published no folder for this Module.
        return { boardModuleFolderPresence: {
          __typename: "BoardModuleFolderPresenceConnection",
          nodes: [{ __typename: "BoardModuleFolderPresence", boardMacId: "office", repositoryAddress: null }],
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  fireEvent.keyDown(await screen.findByRole("button", { name: "Choose where to run" }), { key: "ArrowDown" });
  expect(await screen.findByRole("menuitem", { name: "Run on Office Mac" })).not.toHaveAttribute("aria-disabled");
  const studio = screen.getByRole("menuitem", { name: "Run on Studio Mac" });
  expect(studio).toHaveAttribute("aria-disabled", "true");
  await waitFor(() => expect(studio).toHaveAccessibleDescription(
    "No folder for this Module on Studio Mac. Choose one in Module Manager on Studio Mac.",
  ));
});

it("reads the Module folders again when the menu opens, so a folder chosen later enables Run on", async () => {
  let published = false;
  const runtime: BoardSharingRuntime = {
    subscribe(listener) {
      listener({
        enabled: true,
        localMacId: "home",
        readiness: { kind: "available", macs: [{ linkId: "mini-link", boardMacId: "mini", name: "Mac mini", missing: [], board: "reachable" }] },
        peers: { mini: { kind: "in-step", acceptsRemoteLaunches: true } },
      });
      return () => {};
    },
    launchOnMac: vi.fn(),
    activate: async () => {},
    previewJoin: async () => ({ people: [] }),
    join: async () => ({ backupPath: "unused" }),
    leave: async () => {},
  };
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  mountStudio({
    http,
    boardSharing: runtime,
    children: (
      <>
        <BoardSharingConnection />
        <RunItemAction task={{ id: "story-later", project_id: "project-1" } as WorkItem} moduleId="module-1" registerShortcut={false} />
      </>
    ),
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadBoardModuleRepositories") {
        // The Mini's folder row replicates only after the ticket is open; no Board status changes.
        return { boardModuleFolderPresence: {
          __typename: "BoardModuleFolderPresenceConnection",
          nodes: published ? [{ __typename: "BoardModuleFolderPresence", boardMacId: "mini", repositoryAddress: null }] : [],
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  const caret = await screen.findByRole("button", { name: "Choose where to run" });
  fireEvent.keyDown(caret, { key: "ArrowDown" });
  const mini = () => screen.getByRole("menuitem", { name: "Run on Mac mini" });
  await waitFor(() => expect(mini()).toHaveAccessibleDescription(
    "No folder for this Module on Mac mini. Choose one in Module Manager on Mac mini.",
  ));
  fireEvent.keyDown(mini(), { key: "Escape" });
  published = true;
  fireEvent.keyDown(caret, { key: "ArrowDown" });
  await waitFor(() => expect(mini()).not.toHaveAttribute("aria-disabled"));
  // The row changed in place: the open menu keeps focus where it was.
  expect(screen.getByRole("menuitem", { name: "Run in terminal (default)" })).toHaveFocus();
});

it("[overhaul-972] keeps same-name Macs distinct through selection, pending and confirmation", async () => {
  const firstMac = "10000000-0000-0000-0000-000011111111";
  const secondMac = "20000000-0000-0000-0000-000022222222";
  let answer: (value: LaunchOnBoardMacAnswer) => void = () => {};
  const launchOnMac = vi.fn(() => new Promise<LaunchOnBoardMacAnswer>((resolve) => { answer = resolve; }));
  const runtime: BoardSharingRuntime = {
    subscribe(listener) {
      listener({
        enabled: true,
        localMacId: "home",
        readiness: { kind: "available", macs: [
          { linkId: "first-link", boardMacId: firstMac, name: "Office Mac", missing: [], board: "reachable" },
          { linkId: "second-link", boardMacId: secondMac, name: "Office Mac", missing: [], board: "reachable" },
        ] },
        peers: {
          [firstMac]: { kind: "in-step", acceptsRemoteLaunches: true },
          [secondMac]: { kind: "in-step", acceptsRemoteLaunches: true },
        },
      });
      return () => {};
    },
    launchOnMac,
    activate: async () => {},
    previewJoin: async () => ({ people: [] }),
    join: async () => ({ backupPath: "unused" }),
    leave: async () => {},
  };
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  mountStudio({
    http,
    boardSharing: runtime,
    children: (
      <>
        <BoardSharingConnection />
        <RunItemAction task={{ id: "story-pending", project_id: "project-1" } as WorkItem} moduleId="module-1" registerShortcut={false} />
      </>
    ),
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadBoardModuleRepositories") {
        return { boardModuleFolderPresence: {
          __typename: "BoardModuleFolderPresenceConnection",
          nodes: [firstMac, secondMac].map((boardMacId) => ({
            __typename: "BoardModuleFolderPresence", boardMacId, repositoryAddress: null,
          })),
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  const caret = await screen.findByRole("button", { name: "Choose where to run" });
  fireEvent.keyDown(caret, { key: "ArrowDown" });
  await waitFor(() => expect(screen.getByRole("menuitem", { name: "Run on Office Mac · 11111111" }))
    .not.toHaveAttribute("aria-disabled"));
  const second = screen.getByRole("menuitem", { name: "Run on Office Mac · 22222222" });
  expect(second).not.toHaveAttribute("aria-disabled");
  fireEvent.keyDown(screen.getByRole("menu"), { key: "End" });
  expect(second).toHaveFocus();
  fireEvent.keyDown(second, { key: "Enter" });
  expect(launchOnMac).toHaveBeenCalledOnce();
  expect(launchOnMac).toHaveBeenCalledWith(expect.objectContaining({ boardMacId: secondMac }));
  const main = await screen.findByRole("button", { name: "Starting on Office Mac · 22222222…" });
  expect(main).toHaveAttribute("aria-busy", "true");
  expect(caret).toHaveAttribute("aria-disabled", "true");
  expect(caret).toHaveFocus();
  await act(async () => answer({ kind: "launched", runId: "pending-run", host: "terminal" }));
  expect(await screen.findByRole("button", { name: "Run item" })).toHaveAttribute("aria-busy", "false");
  expect(useClientStore.getState().toasts.at(-1)?.message).toBe("Agent run started on Office Mac · 22222222.");
});

it("lists a roster Mac with this Mac's reason while its own Board link is not running", async () => {
  const runtime: BoardSharingRuntime = {
    subscribe(listener) {
      listener({ enabled: true, localMacId: "home", readiness: { kind: "unavailable" }, peers: { mini: { kind: "unreachable" } } });
      return () => {};
    },
    launchOnMac: vi.fn(),
    activate: async () => {},
    previewJoin: async () => ({ people: [] }),
    join: async () => ({ backupPath: "unused" }),
    leave: async () => {},
  };
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  mountStudio({
    http,
    boardSharing: runtime,
    children: (
      <>
        <BoardSharingConnection />
        <RunItemAction task={{ id: "story-roster", project_id: "project-1" } as WorkItem} moduleId="module-1" registerShortcut={false} />
      </>
    ),
    graphQlExecute: async (document, variables) => {
      switch (documentOperationName(document)) {
        case "LoadBoardSharingMacs":
          return { boardMacs: { __typename: "BoardMacsConnection", nodes: [
            { __typename: "BoardMacs", id: "home", name: "MacBook", person: null },
            { __typename: "BoardMacs", id: "mini", name: "Mac mini", person: null },
          ] } } as never;
        case "LoadBoardModuleRepositories":
          return { boardModuleFolderPresence: { __typename: "BoardModuleFolderPresenceConnection", nodes: [] } } as never;
        default:
          return http.executeGraphQl(document, variables);
      }
    },
  });
  fireEvent.keyDown(await screen.findByRole("button", { name: "Choose where to run" }), { key: "ArrowDown" });
  const mini = screen.getByRole("menuitem", { name: "Run on Mac mini" });
  expect(mini).toHaveAttribute("aria-disabled", "true");
  expect(mini).toHaveAccessibleDescription(
    "Can’t reach Mac mini. Check that Ticketry is running there and that this Mac’s default chat device is My T3 Code (Conversations → Chat devices).",
  );
  expect(screen.queryByRole("menuitem", { name: "Run on MacBook" })).not.toBeInTheDocument();
});
