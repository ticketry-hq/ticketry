import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ModalHost } from "../app/modal/ModalHost";
import { DialogHost } from "../app/shell/DialogHost";
import { WorktreeBlock } from "../features/agents/worktrees";
import { useHasTaskWorktree } from "../features/agents/worktrees/queries/useHasTaskWorktree";
import { studioApolloClient } from "../shared/apollo/client";
import { useModalStore } from "../shared/modal/modalStore";
import type { DirectoryTrustResult } from "../runtime";
import { WorktreeStatusDocument } from "../features/agents/worktrees/generated/worktreeStatus.documents";
import { deferred } from "./workItemCacheFixtures";
import { availableWorktree, installT3WorktreeFixture, linkedWorktree, taskId, t3Preview, type FixtureStatus } from "./t3WorktreeAdoptionFixture";

// Exercise the authored selection while the native schema and generated
// operation land together. The production caller still uses its generated document.
vi.mock("../features/agents/worktrees/generated/worktreeStatus.documents", async () => {
  const { parse } = await import("graphql");
  const { default: source } = await import("../features/agents/worktrees/operations/worktreeStatus.graphql?raw");
  return { WorktreeStatusDocument: parse(source) };
});

const adoptEntry = "Adopt from T3 Code…";
const inputLabel = "T3 Code link or thread ID";
const previewCommand = "desktop_preview_t3_worktree_adoption";
const adoptCommand = "desktop_adopt_t3_worktree";
const unlinkCommand = "desktop_unlink_t3_worktree";

function Availability() {
  return <output aria-label="Changes available">{useHasTaskWorktree(taskId) ? "Yes" : "No"}</output>;
}

function mount() {
  useModalStore.setState({ modalStack: [] });
  return render(<><WorktreeBlock taskId={taskId} moduleId="module" /><Availability /><ModalHost /><DialogHost /></>);
}

async function openAdoption() {
  fireEvent.click(await screen.findByRole("button", { name: adoptEntry }));
  const dialog = within(await screen.findByRole("dialog", { name: "Adopt from T3 Code" }));
  await waitFor(() => expect(dialog.getByRole("textbox", { name: inputLabel })).toHaveFocus());
  return dialog;
}

function enterChat(dialog: ReturnType<typeof within>, chat: string) {
  fireEvent.change(dialog.getByRole("textbox", { name: inputLabel }), { target: { value: chat } });
}

function readStatus() {
  return studioApolloClient().readQuery({ query: WorktreeStatusDocument, variables: { taskId } })?.worktree_status;
}

describe("explicit T3 Code worktree adoption", () => {
  afterEach(() => vi.unstubAllEnvs());

  it("[overhaul-992] adopts only a checked chat and updates the shared status after one confirmed write", async () => {
    let status: FixtureStatus = availableWorktree;
    const adopted = deferred<FixtureStatus>();
    const invoke = vi.fn(async (command: string, _args?: Record<string, unknown>) => {
      if (command === previewCommand) return t3Preview;
      if (command === adoptCommand) return adopted.promise;
      throw new Error(`Unexpected command ${command}`);
    });
    await installT3WorktreeFixture({ invoke, status: () => status });
    mount();
    const dialog = await openAdoption();
    expect(screen.getByRole("button", { name: "+ Worktree" })).toBeVisible();
    expect(dialog.getByRole("button", { name: "Check chat" })).toBeDisabled();
    expect(dialog.queryByRole("button", { name: "Adopt" })).toBeNull();
    const chat = "https://localhost:47830/chat/thread-one";
    enterChat(dialog, ` ${chat} `);
    fireEvent.click(dialog.getByRole("button", { name: "Check chat" }));
    expect(await dialog.findByText(t3Preview.chatTitle)).toBeVisible();
    expect(dialog.getByText(t3Preview.checkoutPath)).toBeVisible();
    expect(dialog.getByText(t3Preview.branch)).toBeVisible();
    expect(invoke.mock.calls).toEqual([[previewCommand, { taskId, chat }]]);
    const adopt = dialog.getByRole("button", { name: "Adopt" });
    fireEvent.click(adopt);
    fireEvent.click(adopt);
    expect(dialog.getByText("Adopting worktree…")).toBeVisible();
    expect(dialog.getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(dialog.getByRole("button", { name: "Close dialog" })).toBeDisabled();
    fireEvent.keyDown(dialog.getByText("Adopting worktree…"), { key: "Escape" });
    expect(invoke.mock.calls).toEqual([
      [previewCommand, { taskId, chat }],
      [adoptCommand, {
        taskId, chat, expectedCheckoutPath: t3Preview.checkoutPath, expectedBranch: t3Preview.branch,
        expectedHead: t3Preview.head, operationId: expect.any(String),
      }],
    ]);
    expect(readStatus()?.kind).toBe("none");
    status = linkedWorktree;
    adopted.resolve(status);
    expect(await screen.findByText("Linked from T3 Code")).toBeVisible();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByLabelText("Changes available")).toHaveTextContent("Yes");
    expect(readStatus()).toMatchObject({ adopted_from_t3: true, path: t3Preview.checkoutPath });
    await waitFor(() => expect(screen.getByRole("button", { name: "Show worktree details" })).toHaveFocus());
  });

  it("[overhaul-993] keeps failed checks editable and cancels an outstanding check before commit", async () => {
    const late = deferred<typeof t3Preview>();
    const invoke = vi.fn()
      .mockRejectedValueOnce("This chat has no local checkout on this Mac.")
      .mockResolvedValueOnce(t3Preview)
      .mockReturnValueOnce(late.promise);
    await installT3WorktreeFixture({ invoke, status: () => availableWorktree });
    mount();
    const dialog = await openAdoption();
    enterChat(dialog, "thread-one");
    fireEvent.click(dialog.getByRole("button", { name: "Check chat" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("no local checkout");
    expect(dialog.getByRole("textbox")).toHaveValue("thread-one");
    expect(dialog.getByRole("button", { name: "Retry check" })).toHaveFocus();
    fireEvent.click(dialog.getByRole("button", { name: "Retry check" }));
    expect(await dialog.findByText(t3Preview.chatTitle)).toBeVisible();
    enterChat(dialog, "thread-two");
    expect(dialog.queryByRole("button", { name: "Adopt" })).toBeNull();
    fireEvent.click(dialog.getByRole("button", { name: "Check chat" }));
    fireEvent.keyDown(dialog.getByText("Checking chat…"), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("button", { name: adoptEntry })).toHaveFocus();
    await act(async () => { late.resolve(t3Preview); });
    expect(invoke.mock.calls.map(([command]) => command)).toEqual([previewCommand, previewCommand, previewCommand]);
    expect(readStatus()?.kind).toBe("none");
  });

  it("[overhaul-994] preserves the link on unlink refusal and retries the same non-destructive intent", async () => {
    let status: FixtureStatus = linkedWorktree;
    const invoke = vi.fn()
      .mockRejectedValueOnce("End the active Ticketry run or terminal before unlinking this checkout.")
      .mockImplementationOnce(async () => { status = availableWorktree; return status; });
    await installT3WorktreeFixture({ invoke, status: () => status });
    mount();
    const openUnlink = async () => {
      fireEvent.click(await screen.findByRole("button", { name: "Show worktree details" }));
      expect(screen.queryByRole("button", { name: "Discard" })).toBeNull();
      fireEvent.click(screen.getByRole("button", { name: "Unlink worktree" }));
      return within(await screen.findByRole("dialog", { name: "Unlink worktree" }));
    };
    const cancelled = await openUnlink();
    expect(cancelled.getByText(/the branch and files stay/i)).toBeVisible();
    expect(cancelled.getByRole("button", { name: "Cancel" })).toHaveFocus();
    fireEvent.click(cancelled.getByRole("button", { name: "Cancel" }));
    expect(invoke).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Show worktree details" })).toHaveFocus();
    const confirmed = await openUnlink();
    fireEvent.click(confirmed.getByRole("button", { name: "Unlink" }));
    expect(await confirmed.findByRole("alert")).toHaveTextContent("End the active Ticketry run");
    expect(readStatus()?.kind).toBe("worktree");
    fireEvent.click(confirmed.getByRole("button", { name: "Retry unlink" }));
    expect(await screen.findByRole("button", { name: adoptEntry })).toBeVisible();
    expect(invoke.mock.calls).toEqual([
      [unlinkCommand, { taskId, operationId: expect.any(String) }],
      [unlinkCommand, invoke.mock.calls[0]?.[1]],
    ]);
    expect(screen.queryByText("Linked from T3 Code")).toBeNull();
    expect(screen.getByLabelText("Changes available")).toHaveTextContent("No");
    await waitFor(() => expect(screen.getByRole("button", { name: adoptEntry })).toHaveFocus());
  });

  it("retries an adoption for the same checked checkout and requires a fresh confirmation after rechecking", async () => {
    let status: FixtureStatus = availableWorktree;
    const moved = { ...t3Preview, head: "abcdef0123456789abcdef0123456789abcdef01" };
    const invoke = vi.fn()
      .mockResolvedValueOnce(t3Preview)
      .mockRejectedValueOnce("The checkout changed. Check the chat again.")
      .mockRejectedValueOnce("The checkout changed. Check the chat again.")
      .mockResolvedValueOnce(moved)
      .mockImplementationOnce(async () => { status = linkedWorktree; return status; });
    await installT3WorktreeFixture({ invoke, status: () => status });
    mount();
    const dialog = await openAdoption();
    enterChat(dialog, "thread-one");
    fireEvent.click(dialog.getByRole("button", { name: "Check chat" }));
    fireEvent.click(await dialog.findByRole("button", { name: "Adopt" }));
    expect(await dialog.findByRole("alert")).toHaveTextContent("The checkout changed");
    expect(dialog.getByRole("textbox")).toHaveValue("thread-one");
    fireEvent.click(dialog.getByRole("button", { name: "Retry adoption" }));
    expect(await dialog.findByRole("alert")).toBeVisible();
    expect(invoke.mock.calls[2]).toEqual(invoke.mock.calls[1]);
    fireEvent.click(dialog.getByRole("button", { name: "Check again" }));
    const confirm = await dialog.findByRole("button", { name: "Adopt" });
    await waitFor(() => expect(confirm).toBeEnabled());
    expect(invoke).toHaveBeenCalledTimes(4);
    fireEvent.click(confirm);
    expect(await screen.findByText("Linked from T3 Code")).toBeVisible();
    expect(invoke.mock.calls[4]?.[1]).toMatchObject({ expectedHead: moved.head });
    expect(invoke.mock.calls[4]?.[1].operationId).not.toBe(invoke.mock.calls[1]?.[1].operationId);
  });

  it("[overhaul-995] checks provider trust on the adopted path and retains the link if trust is deferred", async () => {
    let status: FixtureStatus = availableWorktree;
    const invoke = vi.fn()
      .mockResolvedValueOnce(t3Preview)
      .mockImplementationOnce(async () => { status = linkedWorktree; return status; });
    const trust = vi.fn(async (provider: string, directory: string, approval: string | null): Promise<DirectoryTrustResult> => {
      if (provider !== "codex") return { status: "already_trusted", approval: null, directory };
      if (approval) return { status: "prepared", approval: null, directory };
      return { status: "approval_required", approval: "codex-approval", directory };
    });
    await installT3WorktreeFixture({ invoke, trust, status: () => status });
    mount();
    const adoption = await openAdoption();
    enterChat(adoption, "thread-one");
    fireEvent.click(adoption.getByRole("button", { name: "Check chat" }));
    fireEvent.click(await adoption.findByRole("button", { name: "Adopt" }));

    const consent = await screen.findByRole("dialog", { name: "Trust worktree?" });
    expect(consent).toHaveTextContent(t3Preview.checkoutPath);
    expect(consent).toHaveTextContent("Codex");
    expect(within(consent).getByRole("button", { name: "Cancel" })).toHaveFocus();
    expect(trust.mock.calls.every(([, path, approval]) => path === t3Preview.checkoutPath && approval === null)).toBe(true);
    fireEvent.click(within(consent).getByRole("button", { name: "Cancel" }));
    expect(await screen.findByText("Worktree trust was not approved. Retry to continue.")).toBeVisible();
    expect(readStatus()).toMatchObject({ adopted_from_t3: true, path: t3Preview.checkoutPath });
    await waitFor(() => expect(screen.getByRole("button", { name: "Show worktree details" })).toHaveFocus());

    fireEvent.click(screen.getByRole("button", { name: "Retry trust" }));
    const retry = await screen.findByRole("dialog", { name: "Trust worktree?" });
    fireEvent.click(within(retry).getByRole("button", { name: "Trust worktree" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Retry trust" })).toBeNull());
    expect(trust.mock.calls.filter(([, , approval]) => approval !== null))
      .toEqual([["codex", t3Preview.checkoutPath, "codex-approval"]]);
    expect(invoke.mock.calls.map(([command]) => command)).toEqual([previewCommand, adoptCommand]);
  });

  it("hides Adopt in packaged builds without chat and still offers Unlink to the owner", async () => {
    vi.stubEnv("PROD", true);
    vi.stubEnv("VITE_TICKETRY_AGENT_CHAT", "");
    let status: FixtureStatus = availableWorktree;
    const invoke = vi.fn(async () => { status = availableWorktree; return status; });
    await installT3WorktreeFixture({ invoke, status: () => status });
    mount();
    await screen.findByRole("button", { name: "+ Worktree" });
    expect(screen.queryByRole("button", { name: adoptEntry })).toBeNull();
    status = linkedWorktree;
    await act(() => studioApolloClient().query({
      query: WorktreeStatusDocument, variables: { taskId }, fetchPolicy: "network-only",
    }));
    fireEvent.click(await screen.findByRole("button", { name: "Show worktree details" }));
    expect(screen.queryByRole("button", { name: "Discard" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Unlink worktree" }));
    const confirmation = within(await screen.findByRole("dialog", { name: "Unlink worktree" }));
    fireEvent.click(confirmation.getByRole("button", { name: "Unlink" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "+ Worktree" })).toHaveFocus());
    expect(screen.queryByRole("button", { name: adoptEntry })).toBeNull();
    expect(invoke.mock.calls).toEqual([[unlinkCommand, { taskId, operationId: expect.any(String) }]]);
  });

  it.each([
    ["desktop", { ...availableWorktree, is_shared: true }],
    ["desktop", { ...linkedWorktree, is_shared: true }],
    ["browser", availableWorktree],
  ] as const)("keeps worktree ownership and platform guards on %s", async (platform, status) => {
    const invoke = vi.fn();
    await installT3WorktreeFixture({ invoke, status: () => status, platform });
    mount();
    if (status.kind === "none") await screen.findByRole("button", { name: "+ Worktree" });
    else {
      expect(await screen.findByText("Linked from T3 Code")).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Show worktree details" }));
    }
    expect(screen.queryByRole("button", { name: adoptEntry })).toBeNull();
    expect(screen.queryByRole("button", { name: "Unlink worktree" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Discard" })).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });
});
