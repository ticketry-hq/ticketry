import { BoardSharingConnection } from "../features/board-sharing/boardSharingState";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { BoardSharingNotices } from "../features/board-sharing/BoardSharingNotices";
import { BoardSharingPanel } from "../features/board-sharing/BoardSharingPanel";
import { ChatMoveControls } from "../features/board-sharing/ChatMoveControls";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import type { BoardSharingRuntime, BoardSharingStatus } from "../runtime/boardSharing";
import { desktopBoardSharing } from "../runtime/desktopBoardSharing";
import { createDesktopRuntime, type DesktopInvoke, type DesktopRuntimeListen } from "../runtime/desktopRuntime";
import { FoundationGraphQlError } from "../shared/apollo/errorLink";
import { fixture, mountStudio } from "./seam";

const available: BoardSharingStatus = {
  enabled: false,
  localMacId: "this-mac",
  readiness: {
    kind: "available",
    macs: [{
      linkId: "link-office",
      boardMacId: "office",
      name: "Office Mac",
      missing: [],
      board: "reachable",
    }],
  },
  peers: {},
};

it("[overhaul-967] retries local readiness and shows linked Macs with sharing controls absent", async () => {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  const readBoardSharingStatus = vi.fn<() => Promise<BoardSharingStatus>>()
    .mockRejectedValueOnce(new Error("T3 Code unavailable"))
    .mockResolvedValue({
      enabled: false,
      peers: {},
      readiness: {
        kind: "available",
        localMissing: ["linked-environments"],
        macs: [{ linkId: "office-link", name: "Office Mac", board: "unchecked", missing: ["outbound-full-access"] }],
      },
    });
  mountStudio({
    http,
    runtimeExtensions: { readBoardSharingStatus },
    children: <BoardSharingPanel chooseModuleFolders={vi.fn()} />,
  });
  expect(screen.getByText("Checking T3 Code links on this Mac and linked Macs…")).toBeVisible();
  fireEvent.click(await screen.findByRole("button", { name: "Retry" }));
  const office = await screen.findByRole("region", { name: "Office Mac" });
  expect(within(office).getByText(/Give this Mac a full-access link/)).toBeVisible();
  expect(screen.getByText(/Turn on Linked environments/)).toBeVisible();
  expect(screen.queryByRole("switch", { name: "Share this board" })).toBeNull();
  expect(screen.queryByRole("button", { name: /Join board/ })).toBeNull();
  expect(readBoardSharingStatus).toHaveBeenCalledTimes(2);
});

it("[overhaul-968] activates through the desktop command and refreshes chat targets after GraphQL removal", async () => {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  let enabled = false;
  let refuseActivation = true;
  let membersRemoved: string[] = [];
  const membershipListeners = new Set<() => void>();
  const listen: DesktopRuntimeListen = async (event, callback) => {
    const notify = () => callback({ payload: null });
    if (event === "desktop-board-membership-changed") membershipListeners.add(notify);
    return () => { membershipListeners.delete(notify); };
  };
  const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => {
    if (command === "desktop_runtime_configuration") {
      return { serviceHealth: { state: "ready", service: null, message: null, logPointer: null }, initialNotices: [] };
    }
    if (command === "desktop_board_chat_move_targets") {
      return membersRemoved.length ? [] : [{
        macId: "office", name: "Office Mac", here: false, availability: { kind: "ready" },
      }];
    }
    if (command === "desktop_activate_board_sharing") {
      if (refuseActivation) {
        refuseActivation = false;
        throw "My T3 Code needs to reconnect.";
      }
      enabled = true;
      for (const notify of membershipListeners) notify();
    } else if (command === "desktop_board_sharing_status") {
      return {
        enabled,
        departedMacIds: membersRemoved,
        peers: {},
        ...(enabled ? { localMacId: "local" } : {}),
        readiness: args?.includeReadiness
          ? { kind: "available", activationReady: true, localMissing: [], macs: [] }
          : { kind: "unavailable" },
      };
    }
  });
  const runtime = await createDesktopRuntime({ invoke: invoke as unknown as DesktopInvoke, listen });
  mountStudio({
    http,
    boardSharing: runtime.boardSharing,
    runtimeExtensions: { readBoardSharingStatus: runtime.readBoardSharingStatus },
    children: <>
      <BoardSharingConnection />
      <BoardSharingPanel chooseModuleFolders={vi.fn()} />
      {runtime.chatMove && <ChatMoveControls runId="source" moduleId="module-1" runtime={runtime.chatMove} />}
    </>,
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadBoardSharingMacs") {
        return { boardMacs: { __typename: "BoardMacsConnection", nodes: [{
          __typename: "BoardMacs", id: "office", name: "Office Mac", person: null,
        }] } } as never;
      }
      if (documentOperationName(document) === "RemoveBoardMac") {
        membersRemoved = [String((variables as { macId: string }).macId)];
        return { remove_board_mac: true } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  fireEvent.click(await screen.findByRole("switch", { name: "Share this board" }));
  const activation = screen.getByRole("form", { name: "Turn sharing on" });
  expect(within(activation).getByText("Keep Ticketry running in the background")).toBeVisible();
  expect(within(activation).getByText(/You can change it in Startup/)).toBeVisible();
  fireEvent.change(within(activation).getByRole("textbox", { name: "Name" }), { target: { value: "Alice" } });
  fireEvent.click(within(activation).getByRole("button", { name: "Turn sharing on" }));
  expect(await screen.findByText("My T3 Code needs to reconnect.")).toBeVisible();
  expect(within(activation).getByRole("textbox", { name: "Name" })).toHaveValue("Alice");
  fireEvent.click(within(activation).getByRole("button", { name: "Turn sharing on" }));
  expect(await screen.findByText("Sharing is on for this Mac.")).toBeVisible();
  expect(invoke).toHaveBeenCalledWith("desktop_activate_board_sharing", expect.objectContaining({ name: "Alice" }));
  expect(screen.getByRole("switch", { name: "Share this board" })).toBeChecked();
  expect(await screen.findByRole("button", { name: "Send to Office Mac" })).toBeVisible();
  const targetReads = () => invoke.mock.calls.filter(([command]) => command === "desktop_board_chat_move_targets").length;
  const readsBeforeRemoval = targetReads();
  fireEvent.click(await screen.findByRole("button", { name: "Remove Office Mac" }));
  const removal = screen.getByRole("form", { name: "Remove Mac" });
  fireEvent.click(within(removal).getByRole("button", { name: /Remove/ }));
  // The committed removal re-reads the status that lists departed Macs.
  await waitFor(() => expect(screen.queryByRole("button", { name: "Remove Office Mac" })).toBeNull());
  expect(targetReads()).toBe(readsBeforeRemoval + 1);
  await waitFor(() => expect(screen.queryByRole("button", { name: "Send to Office Mac" })).toBeNull());
  expect(membersRemoved).toEqual(["office"]);
  expect(invoke).not.toHaveBeenCalledWith("desktop_remove_board_mac", expect.anything());
});

it.each([
  ["returned", "Unused ticket numbers were returned to the shared board."],
  ["not-connected", "No connected Mac was available to receive unused ticket numbers."],
  ["unconfirmed", "Ticketry couldn’t confirm whether unused ticket numbers were returned."],
] as const)("[overhaul-969] keeps this Mac’s board after leave with number return %s", async (numberReturn, expected) => {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  let enabled = true;
  let knownReturn = numberReturn;
  const events = new Map<string, (event: { payload: unknown }) => void>();
  const listen: DesktopRuntimeListen = async (event, callback) => {
    events.set(event, callback);
    return () => { events.delete(event); };
  };
  const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => {
    if (command === "desktop_leave_board") {
      enabled = false;
      if (args?.retryNumberReturn === true) knownReturn = "returned";
      events.get("desktop-board-membership-changed")?.({ payload: null });
      return { numberReturn: knownReturn };
    }
    return {
      enabled,
      needsFreshEnrollment: !enabled,
      departedMacIds: enabled ? [] : ["local"],
      peers: {},
      ...(enabled ? { localMacId: "local" } : {}),
      ...(!enabled && knownReturn !== "not-connected" ? { leaveNumberReturn: knownReturn } : {}),
      readiness: args?.includeReadiness
        ? { kind: "available", activationReady: true, localMissing: [], macs: [] }
        : { kind: "unavailable" },
    };
  });
  const runtime = desktopBoardSharing(invoke as unknown as DesktopInvoke, listen);
  mountStudio({
    http,
    boardSharing: runtime.boardSharing,
    runtimeExtensions: { readBoardSharingStatus: runtime.readBoardSharingStatus },
    children: <><BoardSharingConnection /><BoardSharingPanel chooseModuleFolders={vi.fn()} /></>,
  });
  const sharing = await screen.findByRole("switch", { name: "Share this board" });
  await waitFor(() => expect(sharing).toBeChecked());
  fireEvent.click(sharing);
  const confirmation = screen.getByRole("form", { name: "Turn sharing off" });
  expect(within(confirmation).getByText(/This Mac keeps its copy/)).toBeVisible();
  fireEvent.click(within(confirmation).getByRole("button", { name: "Turn sharing off" }));
  expect(await screen.findByText(`This Mac kept its copy of the board. ${expected}`)).toBeVisible();
  expect(await screen.findByText("Sharing is off for this Mac.")).toBeVisible();
  expect(screen.queryByRole("switch", { name: "Share this board" })).toBeNull();
  expect(invoke).toHaveBeenCalledWith("desktop_leave_board", undefined);
  if (numberReturn === "unconfirmed") {
    fireEvent.click(screen.getByRole("button", { name: "Retry number return" }));
    const notice = await screen.findByText(/Unused ticket numbers were returned to the shared board/);
    expect(invoke).toHaveBeenCalledWith("desktop_leave_board", { retryNumberReturn: true });
    expect(screen.queryByRole("button", { name: "Retry number return" })).toBeNull();
    expect(notice).toHaveFocus();
  }
});

function mountBoard(initial = available) {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  let listener: (state: BoardSharingStatus) => void = () => {};
  let savedConsent: boolean | null = null;
  const saveConsent = vi.fn(async (enabled: boolean) => { savedConsent = enabled; });
  const row = () => ({
    __typename: "KeybindingSetting", scope: "host", key: "accepts_remote_launches",
    value: savedConsent, updated_at: "2026-12-10T00:00:00Z",
  });
  const runtime = {
    subscribe: (next) => {
      listener = next;
      next(initial);
      return () => {};
    },
    activate: vi.fn<NonNullable<BoardSharingRuntime["activate"]>>(async (_name, choice) => { if (choice !== undefined) savedConsent = choice; }),
    previewJoin: vi.fn(async (_id: string) => ({ people: [{ id: "alice", name: "Alice" }] })),
    join: vi.fn<NonNullable<BoardSharingRuntime["join"]>>(async (_link, _person, choice) => {
      if (choice !== undefined) savedConsent = choice;
      return { backupPath: "/test/board-before-join.sqlite" };
    }),
    leave: vi.fn(async () => {}),
    refresh: vi.fn(),
  } satisfies BoardSharingRuntime;
  const removed: string[] = [];
  let removalRefusal: Error | null = null;
  const chooseModuleFolders = vi.fn();
  mountStudio({
    http,
    boardSharing: runtime,
    children: <><BoardSharingConnection /><BoardSharingNotices /><BoardSharingPanel chooseModuleFolders={chooseModuleFolders} /></>,
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadRemoteLaunchSetting") {
        return { remote_launch_setting: savedConsent === null ? null : row() } as never;
      }
      if (documentOperationName(document) === "UpdateRemoteLaunchSetting") {
        await saveConsent((variables as { enabled: boolean }).enabled);
        return { update_remote_launch_setting: row() } as never;
      }
      if (documentOperationName(document) === "RemoveBoardMac") {
        const refusal = removalRefusal;
        removalRefusal = null;
        if (refusal) throw refusal;
        removed.push((variables as { macId: string }).macId);
        return { remove_board_mac: true } as never;
      }
      if (documentOperationName(document) === "LoadBoardSharingMacs") {
        return { boardMacs: {
          __typename: "BoardMacsConnection",
          nodes: [{
            __typename: "BoardMacs",
            id: "office",
            name: "Office Mac",
            person: { __typename: "BoardPeople", id: "alice", name: "Alice" },
          }],
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  return {
    runtime,
    removed,
    saveConsent,
    chooseModuleFolders,
    refuseNextRemoval: (refusal: Error) => { removalRefusal = refusal; },
    emit: (state: BoardSharingStatus) => act(() => listener(state)),
  };
}

it("[overhaul-955] explains verified-link requirements and asks for the first Mac's Person", async () => {
  const { runtime, emit } = mountBoard();
  emit({
    ...available,
    readiness: {
      kind: "available",
      macs: [{
        linkId: "link-office",
        name: "Office Mac",
        missing: ["linked-environments", "outbound-full-access", "inbound-full-access", "preview-tunnel", "pairing-permissions"],
        board: "reachable",
        checkedOnMac: true,
      }, {
        linkId: "link-studio",
        name: "Studio Mac",
        missing: [],
        board: "unchecked",
        checkedOnMac: false,
      }, {
        linkId: "link-desk",
        name: "Desk Mac",
        missing: ["inbound-full-access"],
        board: "reachable",
        checkedOnMac: false,
      }],
    },
  });
  expect(screen.getByText("Sharing is off for this Mac.")).toBeVisible();
  expect(screen.getByText(/new pairing link/)).toBeVisible();
  const office = screen.getByRole("region", { name: "Office Mac" });
  expect(within(office).getByText("On Office Mac, give T3 Code a full-access link back to this Mac.")).toBeVisible();
  expect(within(office).getByText("On Office Mac, enable the preview tunnel in T3 Code.")).toBeVisible();
  expect(within(office).queryByText(/Not checked/)).toBeNull();
  const studio = screen.getByRole("region", { name: "Studio Mac" });
  expect(within(studio).getByText("Not checked on Studio Mac: its full-access link back to this Mac and its preview tunnel.")).toBeVisible();
  // Desk Mac reported its link back but not its tunnel switch: only the tunnel stays unknown.
  expect(within(screen.getByRole("region", { name: "Desk Mac" })).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
    "On Desk Mac, give T3 Code a full-access link back to this Mac.",
    "Not checked on Desk Mac: its preview tunnel.",
  ]);
  expect(screen.queryByRole("button", { name: /Join board on/ })).toBeNull();
  await waitFor(() => expect(screen.getByRole("switch", { name: "Accept launches from other machines" })).toBeEnabled());
  fireEvent.click(screen.getByRole("switch", { name: "Share this board" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Name" }), { target: { value: "Alice" } });
  fireEvent.click(within(screen.getByRole("form", { name: "Turn sharing on" })).getByRole("button", { name: "Turn sharing on" }));
  expect(runtime.activate).toHaveBeenCalledWith("Alice", false);
  emit({ ...available, enabled: true });
  expect(await screen.findByText(/On this board · Alice/)).toBeVisible();
});

it("[overhaul-964] shows a refused GraphQL removal, keeps the confirmation open, and lets the person retry", async () => {
  const { runtime, removed, refuseNextRemoval, emit } = mountBoard();
  emit({ ...available, enabled: true });
  refuseNextRemoval(new FoundationGraphQlError("unknown", "this Mac no longer shares this board"));
  fireEvent.click(await screen.findByRole("button", { name: "Remove Office Mac" }));
  const remove = screen.getByRole("button", { name: "Remove Mac" });
  fireEvent.click(remove);
  expect(await screen.findByText(/this Mac no longer shares this board/)).toBeVisible();
  expect(remove).toBeEnabled();
  expect(runtime.refresh).not.toHaveBeenCalled();
  expect(removed).toEqual([]);
  fireEvent.click(remove);
  await waitFor(() => expect(runtime.refresh).toHaveBeenCalledOnce());
  expect(removed).toEqual(["office"]);
  expect(screen.queryByText(/this Mac no longer shares this board/)).toBeNull();
});

it("[overhaul-956] confirms replacement, preserves a failed join, reports the backup, and confirms leave or remove", async () => {
  const { runtime, removed, chooseModuleFolders, emit } = mountBoard();
  await waitFor(() => expect(screen.getByRole("switch", { name: "Accept launches from other machines" })).toBeEnabled());
  runtime.join.mockRejectedValueOnce(new Error("End the running agent on this Mac before joining."));
  fireEvent.click(screen.getByRole("button", { name: "Join board on Office Mac" }));
  expect(await screen.findByText(/board will be replaced/)).toBeVisible();
  fireEvent.change(screen.getByRole("combobox", { name: "Person on this board" }), { target: { value: "alice" } });
  const join = screen.getByRole("button", { name: "Join board" });
  fireEvent.click(join);
  expect(await screen.findByText(/End the running agent/)).toBeVisible();
  expect(screen.getByRole("combobox", { name: "Person on this board" })).toHaveValue("alice");
  fireEvent.click(join);
  expect(await screen.findByText("/test/board-before-join.sqlite")).toBeVisible();
  expect(runtime.join).toHaveBeenLastCalledWith("link-office", { kind: "existing", id: "alice" }, false);
  expect(screen.getByText(/Choose Module folders/)).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Open Module Manager" }));
  expect(chooseModuleFolders).toHaveBeenCalledOnce();
  emit({ ...available, enabled: true });
  fireEvent.click(await screen.findByRole("button", { name: "Remove Office Mac" }));
  expect(screen.getByText(/will no longer sync/)).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Remove Mac" }));
  await waitFor(() => expect(runtime.refresh).toHaveBeenCalledOnce());
  expect(removed).toEqual(["office"]);
  const turnOff = screen.getByRole("switch", { name: "Share this board" });
  await act(async () => {});
  fireEvent.click(turnOff);
  expect(screen.getByText(/keeps its copy/)).toBeVisible();
  fireEvent.click(within(screen.getByRole("form", { name: "Turn sharing off" })).getByRole("button", { name: "Turn sharing off" }));
  expect(runtime.leave).toHaveBeenCalledOnce();
});

it("[overhaul-957] delivers native peer transitions to the footer and clears each notice", async () => {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  let refresh = () => {};
  let status: BoardSharingStatus = {
    enabled: true,
    localMacId: "home",
    departedMacIds: [],
    readiness: { kind: "available", activationReady: false, localMissing: [], macs: [] },
    peers: { office: { kind: "unreachable", acceptsRemoteLaunches: true } },
  };
  const listen: DesktopRuntimeListen = async (event, notify) => {
    if (event === "desktop-board-membership-changed") refresh = () => notify({ payload: null });
    return () => {};
  };
  const invoke = vi.fn(async () => status);
  const { boardSharing } = desktopBoardSharing(invoke as unknown as DesktopInvoke, listen);
  mountStudio({
    http,
    boardSharing,
    children: <><BoardSharingConnection /><BoardSharingNotices /></>,
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadBoardSharingMacs") {
        return { boardMacs: {
          __typename: "BoardMacsConnection",
          nodes: [{ __typename: "BoardMacs", id: "office", name: "Office Mac", person: null }],
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  const update = (next: BoardSharingStatus["peers"], departedMacIds: string[] = []) => {
    status = { ...status, peers: next, departedMacIds };
    act(refresh);
  };

  expect(await screen.findByText(/Office Mac is unreachable/)).toBeVisible();
  update({ office: { kind: "version", updateMacName: "Home Mac" } });
  expect(await screen.findByText(/Update Ticketry on Home Mac/)).toBeVisible();
  update({ office: { kind: "unqualified" } });
  expect(await screen.findByText(/Restore the full-access link to Office Mac/)).toBeVisible();
  update({ office: { kind: "in-step", acceptsRemoteLaunches: true } });
  await waitFor(() => expect(screen.getByRole("status", { name: "Board sync" })).toBeEmptyDOMElement());
  update({ office: { kind: "unreachable" } });
  expect(await screen.findByText(/Office Mac is unreachable/)).toBeVisible();
  update({}, ["office"]);
  await waitFor(() => expect(screen.getByRole("status", { name: "Board sync" })).toBeEmptyDOMElement());
  expect(invoke).toHaveBeenCalledWith("desktop_board_sharing_status", { includeReadiness: false });
});

it("[overhaul-959] keeps launch consent local and includes its optional choice when joining or enabling sharing", async () => {
  const { runtime, saveConsent } = mountBoard();
  const name = "Accept launches from other machines";
  const toggle = screen.getByRole("switch", { name });
  await waitFor(() => expect(toggle).toBeEnabled());
  expect(toggle).not.toBeChecked();

  fireEvent.click(screen.getByRole("switch", { name: "Share this board" }));
  const activate = screen.getByRole("form", { name: "Turn sharing on" });
  const choice = within(activate).getByRole("switch", { name });
  fireEvent.click(choice);
  expect(choice).toBeChecked();
  fireEvent.click(within(activate).getByRole("button", { name: "Cancel" }));
  expect(runtime.activate).not.toHaveBeenCalled();
  expect(screen.getByRole("switch", { name: "Share this board" })).toHaveFocus();
  expect(screen.getByRole("switch", { name })).not.toBeChecked();

  const steadyToggle = screen.getByRole("switch", { name });
  fireEvent.click(steadyToggle);
  await waitFor(() => expect(steadyToggle).toBeChecked());
  expect(saveConsent).toHaveBeenCalledWith(true);
  await waitFor(() => expect(steadyToggle).not.toHaveAttribute("aria-disabled"));
  saveConsent.mockRejectedValueOnce(new Error("write failed"));
  fireEvent.click(steadyToggle);
  expect(await screen.findByText(/Couldn’t save this Mac’s launch setting/)).toBeVisible();
  expect(steadyToggle).toBeChecked();

  fireEvent.click(screen.getByRole("button", { name: "Join board on Office Mac" }));
  const join = await screen.findByRole("form", { name: "Join board" });
  const joinChoice = within(join).getByRole("switch", { name });
  expect(joinChoice).toBeChecked();
  fireEvent.click(joinChoice);
  fireEvent.change(within(join).getByRole("combobox", { name: "Person on this board" }), { target: { value: "alice" } });
  fireEvent.click(within(join).getByRole("button", { name: "Join board" }));
  await waitFor(() => expect(runtime.join).toHaveBeenCalledWith("link-office", { kind: "existing", id: "alice" }, false));
});

it("[overhaul-990] names the join source in the footer while a join finishes, then a Mac that stopped to protect deleted work", async () => {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  let refresh = () => {};
  let status: BoardSharingStatus = {
    enabled: true,
    localMacId: "home",
    departedMacIds: [],
    readiness: { kind: "available", activationReady: false, localMissing: [], macs: [] },
    peers: { office: { kind: "unreachable" }, studio: { kind: "unreachable" } },
    journal: { join: { sourceMacId: "office", state: "finishing" }, historyKeptFor: [] },
  };
  const listen: DesktopRuntimeListen = async (event, notify) => {
    if (event === "desktop-board-membership-changed") refresh = () => notify({ payload: null });
    return () => {};
  };
  const invoke = vi.fn(async () => status);
  const { boardSharing } = desktopBoardSharing(invoke as unknown as DesktopInvoke, listen);
  mountStudio({
    http,
    boardSharing,
    children: <><BoardSharingConnection /><BoardSharingNotices /></>,
    graphQlExecute: async (document, variables) => {
      if (documentOperationName(document) === "LoadBoardSharingMacs") {
        return { boardMacs: {
          __typename: "BoardMacsConnection",
          nodes: [
            { __typename: "BoardMacs", id: "office", name: "Office Mac", person: null },
            { __typename: "BoardMacs", id: "studio", name: "Studio Mac", person: null },
          ],
        } } as never;
      }
      return http.executeGraphQl(document, variables);
    },
  });
  const footer = () => screen.getByRole("status", { name: "Board sync" });
  const update = (next: Partial<BoardSharingStatus>) => {
    status = { ...status, ...next };
    act(refresh);
  };

  // Joining syncs only through Office Mac, so Studio Mac is waiting, not unreachable.
  expect(await screen.findByText(/Finish joining through Office Mac\. Keep Ticketry open on Office Mac/)).toBeVisible();
  expect(footer()).toHaveTextContent("Office Mac is unreachable");
  expect(footer()).not.toHaveTextContent("Studio Mac");
  update({
    journal: { historyKeptFor: [{ macId: "studio", reason: "catching-up" }] },
    peers: { office: { kind: "in-step" }, studio: { kind: "protected" } },
  });
  expect(await screen.findByText(
    "Sync with Studio Mac stopped to protect deleted work. Remove Studio Mac, then join the board again from Studio Mac.",
  )).toBeVisible();
  // History kept for a Mac is healthy waiting: the footer stays silent about it.
  expect(footer()).not.toHaveTextContent(/History kept/);
  update({ peers: { office: { kind: "in-step" } }, departedMacIds: ["studio"], journal: { historyKeptFor: [] } });
  await waitFor(() => expect(footer()).toBeEmptyDOMElement());
});

it("[overhaul-991] shows an expired join, kept history, and a protected Mac in Settings", async () => {
  const { emit } = mountBoard();
  emit({
    ...available,
    needsFreshEnrollment: true,
    journal: { join: { sourceMacId: "office", state: "expired" }, historyKeptFor: [] },
  });
  const history = await screen.findByRole("status", { name: "Board history" });
  expect(history).toHaveTextContent("This join expired. Join the board again.");
  expect(screen.queryByText("Check a linked Mac to join its board again.")).toBeNull();
  expect(screen.getByRole("button", { name: "Join board on Office Mac" })).toBeVisible();

  emit({
    ...available,
    enabled: true,
    peers: { office: { kind: "protected" } },
    journal: { historyKeptFor: [
      { macId: "office", reason: "catching-up" },
      { macId: "mac-not-synced", reason: "catching-up" },
      { macId: "mac-new", reason: "joining" },
      { macId: "mac-removed", reason: "removed" },
    ] },
  });
  expect(await screen.findByText(
    "History kept for Office Mac and a Mac that has not synced yet until they catch up.",
  )).toBeVisible();
  expect(screen.getByText("History kept for a Mac that is joining until it finishes joining.")).toBeVisible();
  expect(screen.getByText("History kept for a removed Mac until the other Macs catch up.")).toBeVisible();
  expect(screen.queryByText(/This join expired/)).toBeNull();
  const office = screen.getByRole("region", { name: "Office Mac" });
  expect(within(office).getByText(/Sync with Office Mac stopped to protect deleted work/)).toBeVisible();
  expect(within(office).getByRole("button", { name: "Remove Office Mac" })).toBeVisible();

  emit({ ...available, enabled: true, journal: { historyKeptFor: [] } });
  await waitFor(() => expect(screen.queryByRole("status", { name: "Board history" })).toBeNull());
});
