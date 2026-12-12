import { useState } from "react";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { ChatMoveControls } from "../features/board-sharing/ChatMoveControls";
import { useLaunchModuleFolder } from "../features/board-sharing/useLaunchModuleFolder";
import { documentOperationName } from "../graphql-foundation/typedDocument";
import type { ChatMoveRuntime, ChatMoveTarget } from "../runtime/moveChat";
import { useClientStore } from "../state/clientStore";
import { resetStudioApolloClient } from "../shared/apollo/client";
import type { PrepareBoardModuleFolder } from "../runtime/moduleRepository";
import { fixture, mountStudio } from "./seam";

const repository = { sourceMacId: "desk", repositoryAddress: "https://git.example.test/team/repo.git" };

function mountContinuation(children: React.ReactNode, options: {
  prepare?: (request: PrepareBoardModuleFolder) => Promise<void>;
} = {}) {
  const http = fixture();
  http.tree("module-1", { rootIds: [], children: {}, order: [] });
  const saved: string[] = [];
  const prepare = vi.fn(options.prepare ?? (async (_request: PrepareBoardModuleFolder) => {}));
  mountStudio({
    http,
    children,
    runtimeExtensions: { prepareBoardModuleFolder: prepare },
    graphQlExecute: async (document, variables) => {
      switch (documentOperationName(document)) {
        case "LoadModuleLinks":
          return { moduleLinks: { __typename: "ModuleLinksConnection", nodes: [] } } as never;
        case "LoadBoardSharingMacs":
          return { boardMacs: { __typename: "BoardMacsConnection", nodes: [{
            __typename: "BoardMacs", id: repository.sourceMacId, name: "Desk Mac", person: null,
          }] } } as never;
        case "LoadBoardModuleRepositories":
          return { boardModuleFolderPresence: { __typename: "BoardModuleFolderPresenceConnection", nodes: [{
            __typename: "BoardModuleFolderPresence",
            boardMacId: repository.sourceMacId,
            repositoryAddress: repository.repositoryAddress,
          }] } } as never;
        case "SetModuleLink": {
          const { moduleId, path } = variables as { moduleId: string; path: string };
          saved.push(path);
          return { set_module_link: { __typename: "ModuleLinks", id: "link-1", moduleId, path } } as never;
        }
        default:
          return http.executeGraphQl(document, variables);
      }
    },
  });
  return { prepare, saved };
}

function moveRuntime(targets: readonly ChatMoveTarget[]) {
  return {
    subscribe: (_runId, listen) => { listen(targets); return () => {}; },
    move: vi.fn<ChatMoveRuntime["move"]>(async ({ destinationMacId }) => ({
      kind: "moved", destinationRunId: "fresh-run", destinationMacId,
    })),
    startConflictResolution: vi.fn<NonNullable<ChatMoveRuntime["startConflictResolution"]>>(async () => {}),
  } satisfies ChatMoveRuntime;
}

it("[overhaul-960] checks or clones on this Mac and resumes the same Move after linking", async () => {
  const runtime = moveRuntime([
    { macId: "laptop", name: "Laptop", here: true, availability: { kind: "needs-folder", repository } },
  ]);
  const { prepare, saved } = mountContinuation(
    <ChatMoveControls runId="remote-run" moduleId="module-1" runtime={runtime} />,
    { prepare: async (request) => {
      if (request.mode === "existing") throw "This folder is not a checkout of the board repository.";
    } },
  );
  fireEvent.click(screen.getByRole("button", { name: "Move here" }));
  const confirm = screen.getByRole("dialog", { name: "Move chat to Laptop?" });
  expect(confirm).toHaveTextContent("The original chat stops and remains readable.");
  expect(runtime.move).not.toHaveBeenCalled();
  fireEvent.click(within(confirm).getByRole("button", { name: "Choose folder" }));
  const dialog = screen.getByRole("dialog", { name: "Choose a folder to finish moving" });
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Module folder" }), { target: { value: "/disposable/checkout" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Use existing checkout" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent("not a checkout");
  expect(runtime.move).not.toHaveBeenCalled();
  fireEvent.click(within(dialog).getByRole("button", { name: "Clone repository" }));
  expect(await screen.findByText("Fresh chat started on Laptop.")).toBeVisible();
  expect(saved).toEqual(["/disposable/checkout"]);
  expect(prepare).toHaveBeenLastCalledWith({
    moduleId: "module-1", ...repository, path: "/disposable/checkout", mode: "clone",
  });
  expect(runtime.move).toHaveBeenCalledWith(expect.objectContaining({ runId: "remote-run", destinationMacId: "laptop" }));
  expect(runtime.move).toHaveBeenCalledOnce();
});

function LaunchFromHere({ launch }: { launch(): void }) {
  const folder = useLaunchModuleFolder("module-1", "ticket-1");
  return <><button type="button" onClick={() => void folder.launch(launch)}>Run item</button>{folder.prompt}</>;
}

it("[overhaul-961] defers a local launch until the board checkout is linked", async () => {
  const launch = vi.fn();
  const { prepare, saved } = mountContinuation(<LaunchFromHere launch={launch} />);
  fireEvent.click(screen.getByRole("button", { name: "Run item" }));
  const dialog = await screen.findByRole("dialog", { name: "Choose a folder to launch here" });
  expect(dialog).toHaveTextContent(repository.repositoryAddress);
  expect(await within(dialog).findByText("Desk Mac uses this repository.")).toBeVisible();
  expect(launch).not.toHaveBeenCalled();
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Module folder" }), { target: { value: "/disposable/clone" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Clone repository" }));
  await waitFor(() => expect(launch).toHaveBeenCalledOnce());
  expect(prepare).toHaveBeenCalledWith({ moduleId: "module-1", ...repository, path: "/disposable/clone", mode: "clone" });
  expect(saved).toEqual(["/disposable/clone"]);
});

function MoveControlsWithTabSwitch({ runtime }: { runtime: ChatMoveRuntime }) {
  const [chatOpen, setChatOpen] = useState(true);
  const [ended, setEnded] = useState(false);
  return <>
    <button type="button" onClick={() => setChatOpen(!chatOpen)}>Switch chat</button>
    <button type="button" onClick={() => setEnded(true)}>Observe source end</button>
    {chatOpen && <ChatMoveControls runId="local-run" moduleId="module-1" runtime={runtime} ended={ended} />}
  </>;
}

it("[overhaul-966] reuses a pending Move after reload and distinguishes a post-copy refusal", async () => {
  const runtime = moveRuntime([
    { macId: "office", name: "Office Mac", here: false, availability: { kind: "ready" } },
  ]);
  runtime.move.mockRejectedValueOnce(new Error("lost reply"))
    .mockResolvedValueOnce({ kind: "pending" })
    .mockResolvedValueOnce({ kind: "refused", reason: "Destination chat was refused.", codeCopied: true })
    .mockResolvedValueOnce({ kind: "moved", destinationRunId: "fresh-run", destinationMacId: "office" });
  mountContinuation(<MoveControlsWithTabSwitch runtime={runtime} />);
  const send = screen.getByRole("button", { name: "Send to Office Mac" });
  send.focus();
  fireEvent.click(send);
  const confirm = screen.getByRole("dialog", { name: "Move chat to Office Mac?" });
  expect(confirm).toHaveTextContent(/starts a fresh chat there with a link to the original/);
  const cancel = within(confirm).getByRole("button", { name: "Cancel" });
  expect(cancel).toHaveFocus();
  fireEvent.keyDown(cancel, { key: "Escape" });
  expect(confirm).not.toBeInTheDocument();
  expect(send).toHaveFocus();
  expect(runtime.move).not.toHaveBeenCalled();
  fireEvent.click(send);
  fireEvent.click(screen.getByRole("button", { name: "Move chat" }));
  const retry = await screen.findByRole("button", { name: "Retry Move" });
  expect(send).toBeDisabled();
  expect(screen.queryByText(/still running on its original Mac/)).toBeNull();
  const switchTab = screen.getByRole("button", { name: "Switch chat" });
  fireEvent.click(switchTab);
  expect(retry).not.toBeInTheDocument();
  await act(async () => resetStudioApolloClient());
  fireEvent.click(switchTab);
  fireEvent.click(screen.getByRole("button", { name: "Retry Move" }));
  fireEvent.click(await screen.findByRole("button", { name: "Retry Move" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Code reached Office Mac. Destination chat was refused. The chat is still running on its original Mac.",
  );
  fireEvent.click(screen.getByRole("button", { name: "Observe source end" }));
  fireEvent.click(screen.getByRole("button", { name: "Retry Move" }));
  expect(await screen.findByText("Fresh chat started on Office Mac.")).toBeVisible();
  const first = runtime.move.mock.calls[0]![0];
  expect(first.operationId).toMatch(/^[a-f0-9-]{36}$/);
  expect(runtime.move.mock.calls).toEqual([[first], [first], [first], [first]]);
});

it("[overhaul-971] confirms a new Move when the destination recorded a failed launch", async () => {
  const runtime = moveRuntime([
    { macId: "office", name: "Office Mac", here: false, availability: { kind: "ready" } },
  ]);
  runtime.move.mockResolvedValueOnce({
    kind: "refused", reason: "Fresh chat failed to start.", codeCopied: true, retrySameOperation: false,
  }).mockResolvedValueOnce({
    kind: "moved", destinationRunId: "fresh-run", destinationMacId: "office", sourceRetired: false,
  });
  mountContinuation(<ChatMoveControls runId="for-new-move" moduleId="module-1" runtime={runtime} />);
  const send = screen.getByRole("button", { name: "Send to Office Mac" });
  fireEvent.click(send);
  fireEvent.click(screen.getByRole("button", { name: "Move chat" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Code reached Office Mac. Fresh chat failed to start.");
  expect(screen.queryByRole("button", { name: "Retry Move" })).not.toBeInTheDocument();
  const [first] = runtime.move.mock.calls[0]!;

  fireEvent.click(send);
  expect(screen.getByRole("dialog", { name: "Move chat to Office Mac?" })).toBeVisible();
  expect(runtime.move).toHaveBeenCalledOnce();
  fireEvent.click(screen.getByRole("button", { name: "Move chat" }));
  const partialSuccess = "The new chat started. The original chat is still running.";
  expect(await screen.findByText(partialSuccess)).toBeVisible();
  expect(useClientStore.getState().toasts.at(-1)?.message).toBe(partialSuccess);
  const [second] = runtime.move.mock.calls[1]!;
  expect(second).toEqual({ ...first, operationId: expect.any(String) });
  expect(second.operationId).not.toEqual(first.operationId);
});

it("[overhaul-962] shows Move availability, retryable Send to refusals and conflict recovery", async () => {
  const runtime = moveRuntime([
    { macId: "office", name: "Office Mac", here: false, availability: { kind: "ready" } },
    { macId: "travel", name: "Travel Mac", here: false, availability: { kind: "unavailable", reason: "Travel Mac is unreachable." } },
    { macId: "backup", name: "Backup Mac", here: false, availability: { kind: "needs-folder", repository } },
  ]);
  runtime.move.mockResolvedValueOnce({
    kind: "refused", reason: "Office Mac no longer accepts launches from other Macs.",
    codeCopied: false, retrySameOperation: true,
  }).mockResolvedValueOnce({
    kind: "refused",
    reason: "Git could not push the ticket branch. Resolve the push issue on the source Mac and retry Move.",
    codeCopied: false,
    retrySameOperation: true,
  }).mockResolvedValue({ kind: "conflict", sourceMacName: "Home Mac", destinationMacName: "Office Mac" });
  mountContinuation(<ChatMoveControls runId="local-run" moduleId="module-1" runtime={runtime} />);
  expect(screen.getByRole("button", { name: "Send to Travel Mac" })).toBeDisabled();
  expect(screen.getByText("Travel Mac is unreachable.")).toBeVisible();
  expect(screen.queryByRole("button", { name: "Send to Backup Mac" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Send to Office Mac" }));
  fireEvent.click(screen.getByRole("button", { name: "Move chat" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Office Mac no longer accepts launches from other Macs. The chat is still running on its original Mac.",
  );
  expect(screen.queryByText(/Code reached/)).not.toBeInTheDocument();
  const [first] = runtime.move.mock.calls[0]!;
  fireEvent.click(screen.getByRole("button", { name: "Send to Office Mac" }));
  expect(runtime.move).toHaveBeenCalledTimes(2);
  expect(runtime.move).toHaveBeenLastCalledWith(first);
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Git could not push the ticket branch. Resolve the push issue on the source Mac and retry Move. The chat is still running on its original Mac.",
  );
  expect(screen.queryByText(/Code reached/)).not.toBeInTheDocument();
  expect(screen.queryByText(/Move outcome pending/)).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Send to Office Mac" }));
  expect(runtime.move).toHaveBeenCalledTimes(3);
  expect(runtime.move).toHaveBeenLastCalledWith(first);
  expect(await screen.findByRole("alert")).toHaveTextContent(/Both Macs changed.*still running on its original Mac/);
  fireEvent.click(screen.getByRole("button", { name: "Start a local chat to resolve" }));
  expect(runtime.startConflictResolution).toHaveBeenCalledWith("local-run", expect.stringMatching(/Home Mac.*Office Mac/));
});

it("[overhaul-1001] keeps destination checkout guidance and the same Move through reload", async () => {
  const runtime = moveRuntime([
    { macId: "office", name: "Office Mac", here: false, availability: { kind: "ready" } },
  ]);
  const reason = "Move the untracked files to a safe location on the destination Mac and retry Move.";
  runtime.move.mockResolvedValueOnce({ kind: "checkout_blocked", reason });
  mountContinuation(<MoveControlsWithTabSwitch runtime={runtime} />);
  fireEvent.click(screen.getByRole("button", { name: "Send to Office Mac" }));
  fireEvent.click(screen.getByRole("button", { name: "Move chat" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(reason);
  expect(screen.queryByText(/Move outcome pending/)).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Send to Office Mac" })).toBeDisabled();
  const [first] = runtime.move.mock.calls[0]!;

  const switchChat = screen.getByRole("button", { name: "Switch chat" });
  fireEvent.click(switchChat);
  await act(async () => resetStudioApolloClient());
  fireEvent.click(switchChat);
  expect(await screen.findByRole("alert")).toHaveTextContent(reason);
  fireEvent.click(screen.getByRole("button", { name: "Retry Move" }));
  expect(await screen.findByText("Fresh chat started on Office Mac.")).toBeVisible();
  expect(runtime.move.mock.calls).toEqual([[first], [first]]);
});
