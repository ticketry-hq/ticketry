import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { scratchBucketId, useTerminalStore, type SessionMeta } from "../agents/terminal";
import { useChangesWorkspace } from "../agents/worktrees";
import { toast, useClientStore } from "../../state/clientStore";
import { publishRenderedTabOrder } from "../workspace-tabs/renderedTabOrder";
import { useSurfaceFocusHandoff } from "../workspace-tabs/surfaceFocusHandoff";
import type { WorkspaceTabIdentity } from "../workspace-tabs/types";
import {
  readStudioWorkspaceTarget,
  rememberStudioWorkspaceTarget,
} from "../workspace-state/studioWorkspaceTarget";
import { closeChat } from "./closeChat";
import { useClosingChats } from "./closingChats";
import { useEndChatFailures } from "./endChatFailures";
import { resetChatTabDismissalsForTests } from "./chatTabDismissals";

const closeView = vi.hoisted(() => vi.fn(async () => {}));
const closeAgentRun = vi.hoisted(() => vi.fn<(runId: string, host?: string) => Promise<boolean>>());

vi.mock("../../runtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../runtime")>()),
  studioRuntime: () => ({ agentChat: { views: { close: closeView } } }),
}));

vi.mock("../agents/actions/agentRunActions", () => ({ closeAgentRun }));

const TICKET = "task-1";
const SCRATCH = scratchBucketId("module-1");

function session(sessionId: string, agentRunId: string): SessionMeta {
  return {
    sessionId,
    taskId: TICKET,
    projectId: "project-1",
    moduleId: "module-1",
    agent: "codex",
    status: "ready",
    transport: "ready",
    isPlanning: false,
    isInstant: false,
    initialPrompt: null,
    agentRunId,
  };
}

/** Defers a close so the test can look at the page while it is in flight. */
function deferredClose(): { resolve: () => void; reject: (error: Error) => void } {
  let resolve!: () => void;
  let reject!: (error: Error) => void;
  closeAgentRun.mockImplementationOnce(() => new Promise<boolean>((done, fail) => {
    resolve = () => done(true);
    reject = fail;
  }));
  return { resolve: () => resolve(), reject: (error) => reject(error) };
}

function showTicketChat(runId: string, order: readonly WorkspaceTabIdentity[]): () => void {
  useClientStore.setState({
    workspaces: {
      [TICKET]: { active: "chat", activeDocId: null, closedDocIds: [], activeChatRunId: runId },
    },
    activeByTask: {},
  });
  rememberStudioWorkspaceTarget(TICKET, { kind: "chat", agentRunId: runId });
  return publishRenderedTabOrder(TICKET, order);
}

const DETAILS: WorkspaceTabIdentity = { kind: "details" };
const TERMINAL: WorkspaceTabIdentity = { kind: "terminal", id: "session-t" };

describe("closeChat for a hosted chat", () => {
  let unpublish = () => {};

  beforeEach(() => {
    localStorage.clear();
    closeView.mockClear();
    closeAgentRun.mockReset();
    closeAgentRun.mockResolvedValue(true);
    useTerminalStore.setState({
      sessions: { "session-t": session("session-t", "run-t") },
      sessionByRun: { "run-t": "session-t" },
    });
    useChangesWorkspace.setState({ active: false });
    useClosingChats.setState({ closing: {} });
    useEndChatFailures.setState({ failures: {} });
    vi.spyOn(console, "warn").mockImplementation(() => {});
  });

  afterEach(() => {
    unpublish();
    vi.restoreAllMocks();
  });

  it("selects the next tab as soon as the close is sent, and remembers it", async () => {
    unpublish = showTicketChat("chat-1", [
      DETAILS, TERMINAL, { kind: "chat", id: "chat-1" }, { kind: "chat", id: "chat-2" },
    ]);
    const answer = deferredClose();
    const closing = closeChat(TICKET, "chat-1");
    const workspace = useClientStore.getState().workspaces[TICKET];
    expect(workspace).toMatchObject({ active: "chat", activeChatRunId: "chat-2" });
    expect(readStudioWorkspaceTarget(TICKET)).toEqual({ kind: "chat", agentRunId: "chat-2" });
    expect(useClosingChats.getState().closing).toEqual({ "chat-1": true });
    answer.resolve();
    await expect(closing).resolves.toBe(true);
    expect(useClosingChats.getState().closing).toEqual({});
    expect(closeView).toHaveBeenCalledWith("chat-1");
  });

  it("selects the previous tab when the closed chat was the last one", async () => {
    unpublish = showTicketChat("chat-1", [DETAILS, TERMINAL, { kind: "chat", id: "chat-1" }]);
    await closeChat(TICKET, "chat-1");
    const workspace = useClientStore.getState();
    expect(workspace.workspaces[TICKET]?.active).toBe("terminal");
    expect(workspace.activeByTask[TICKET]).toBe("session-t");
    expect(readStudioWorkspaceTarget(TICKET)).toEqual({ kind: "terminal", agentRunId: "run-t" });
  });

  it("lands on Details when no run tab is left", async () => {
    unpublish = showTicketChat("chat-1", [DETAILS, { kind: "chat", id: "chat-1" }]);
    await closeChat(TICKET, "chat-1");
    expect(useClientStore.getState().workspaces[TICKET]?.active).toBe("details");
    expect(readStudioWorkspaceTarget(TICKET)).toEqual({ kind: "details" });
  });

  describe("focus follows the selection", () => {
    it("to the terminal that takes over", async () => {
      const original = useTerminalStore.getState().focusSession;
      const focusSession = vi.fn();
      useTerminalStore.setState({ focusSession });
      try {
        unpublish = showTicketChat("chat-1", [DETAILS, TERMINAL, { kind: "chat", id: "chat-1" }]);
        await closeChat(TICKET, "chat-1");
        expect(focusSession).toHaveBeenCalledWith("session-t");
      } finally {
        useTerminalStore.setState({ focusSession: original });
      }
    });

    it("to Details through the workspace's surface-focus request", async () => {
      const request = vi.fn();
      const mounted = renderHook(() => useSurfaceFocusHandoff(TICKET, request));
      unpublish = showTicketChat("chat-1", [DETAILS, { kind: "chat", id: "chat-1" }]);
      await closeChat(TICKET, "chat-1");
      expect(request).toHaveBeenCalledWith({ kind: "details" });
      mounted.unmount();
    });

    it("to a chat by its own view, with no surface request", async () => {
      const request = vi.fn();
      const mounted = renderHook(() => useSurfaceFocusHandoff(TICKET, request));
      unpublish = showTicketChat("chat-1", [DETAILS, { kind: "chat", id: "chat-1" }, { kind: "chat", id: "chat-2" }]);
      await closeChat(TICKET, "chat-1");
      expect(useClientStore.getState().workspaces[TICKET]?.activeChatRunId).toBe("chat-2");
      expect(request).not.toHaveBeenCalled();
      mounted.unmount();
    });
  });

  it("lands a Conversations chat on Details", async () => {
    useClientStore.setState({
      workspaces: {
        [SCRATCH]: { active: "chat", activeDocId: null, closedDocIds: [], activeChatRunId: "chat-1" },
      },
    });
    unpublish = publishRenderedTabOrder(SCRATCH, [DETAILS, { kind: "chat", id: "chat-1" }]);
    await expect(closeChat(SCRATCH, "chat-1")).resolves.toBe(true);
    expect(useClientStore.getState().workspaces[SCRATCH]?.active).toBe("details");
    expect(readStudioWorkspaceTarget(SCRATCH)).toEqual({ kind: "details" });
    expect(closeAgentRun).toHaveBeenCalledWith("chat-1", "t3_thread");
  });

  it("hands a Conversations chat's focus to the Conversations tree, not its hidden workspace", async () => {
    const request = vi.fn();
    const mounted = renderHook(() => useSurfaceFocusHandoff(SCRATCH, request));
    const pane = document.createElement("div");
    pane.dataset.pane = "tasks";
    const tree = document.createElement("ul");
    tree.setAttribute("role", "tree");
    tree.tabIndex = 0;
    pane.append(tree);
    document.body.append(pane);
    try {
      useClientStore.setState({
        workspaces: {
          [SCRATCH]: { active: "chat", activeDocId: null, closedDocIds: [], activeChatRunId: "chat-1" },
        },
      });
      unpublish = publishRenderedTabOrder(SCRATCH, [DETAILS, { kind: "chat", id: "chat-1" }]);
      const answer = deferredClose();
      const closing = closeChat(SCRATCH, "chat-1");
      expect(document.activeElement).toBe(tree);
      answer.resolve();
      await closing;
      expect(request).not.toHaveBeenCalled();
    } finally {
      pane.remove();
      mounted.unmount();
    }
  });

  it("leaves the selection alone when the closed chat is not selected", async () => {
    unpublish = showTicketChat("chat-2", [
      DETAILS, { kind: "chat", id: "chat-1" }, { kind: "chat", id: "chat-2" },
    ]);
    await closeChat(TICKET, "chat-1");
    expect(useClientStore.getState().workspaces[TICKET]).toMatchObject({
      active: "chat", activeChatRunId: "chat-2",
    });
    expect(readStudioWorkspaceTarget(TICKET)).toEqual({ kind: "chat", agentRunId: "chat-2" });
  });

  it("sends one request when the chat is closed again while its close is in flight", async () => {
    unpublish = showTicketChat("chat-1", [DETAILS, { kind: "chat", id: "chat-1" }]);
    const answer = deferredClose();
    const first = closeChat(TICKET, "chat-1");
    await expect(closeChat(TICKET, "chat-1")).resolves.toBe(false);
    answer.resolve();
    await first;
    expect(closeAgentRun).toHaveBeenCalledTimes(1);
  });

  it("never hands the selection to a chat whose own close is still in flight", async () => {
    unpublish = showTicketChat("chat-1", [
      DETAILS, TERMINAL, { kind: "chat", id: "chat-1" }, { kind: "chat", id: "chat-2" },
    ]);
    const firstAnswer = deferredClose();
    const first = closeChat(TICKET, "chat-1");
    expect(useClientStore.getState().workspaces[TICKET]?.activeChatRunId).toBe("chat-2");
    const secondAnswer = deferredClose();
    const second = closeChat(TICKET, "chat-2");
    const workspace = useClientStore.getState();
    expect(workspace.workspaces[TICKET]?.active).toBe("terminal");
    expect(workspace.activeByTask[TICKET]).toBe("session-t");
    expect(readStudioWorkspaceTarget(TICKET)).toEqual({ kind: "terminal", agentRunId: "run-t" });
    secondAnswer.resolve();
    firstAnswer.resolve();
    await expect(Promise.all([first, second])).resolves.toEqual([true, true]);
    expect(useClientStore.getState().workspaces[TICKET]?.active).toBe("terminal");
  });

  it("moves off a chat that was selected again while its close was in flight", async () => {
    unpublish = showTicketChat("chat-1", [DETAILS, TERMINAL, { kind: "chat", id: "chat-1" }]);
    const answer = deferredClose();
    const closing = closeChat(TICKET, "chat-1");
    expect(useClientStore.getState().workspaces[TICKET]?.active).toBe("terminal");
    const reselected = showTicketChat("chat-1", []);
    answer.resolve();
    await expect(closing).resolves.toBe(true);
    reselected();
    expect(useClientStore.getState().workspaces[TICKET]?.active).toBe("details");
    expect(readStudioWorkspaceTarget(TICKET)).toEqual({ kind: "details" });
  });

  it("clears a refused End once the chat closes", async () => {
    unpublish = showTicketChat("chat-1", [DETAILS, { kind: "chat", id: "chat-1" }]);
    useEndChatFailures.getState().recordFailure("chat-1", "database is locked");
    await closeChat(TICKET, "chat-1");
    expect(useEndChatFailures.getState().failures).toEqual({});
  });

  it("reports a refused close and keeps the chat's view, without marking End refused", async () => {
    unpublish = showTicketChat("chat-1", [DETAILS, { kind: "chat", id: "chat-1" }]);
    const error = vi.spyOn(toast, "error").mockImplementation(() => 0);
    closeAgentRun.mockRejectedValueOnce(new Error("database is locked"));
    await expect(closeChat(TICKET, "chat-1")).resolves.toBe(false);
    expect(error).toHaveBeenCalledWith("Chat could not be closed: database is locked");
    expect(closeView).not.toHaveBeenCalled();
    expect(useEndChatFailures.getState().failures).toEqual({});
    expect(useClosingChats.getState().closing).toEqual({});
  });

  it("does nothing while Changes owns the window", async () => {
    unpublish = showTicketChat("chat-1", [DETAILS, { kind: "chat", id: "chat-1" }]);
    useChangesWorkspace.setState({ active: true });
    await expect(closeChat(TICKET, "chat-1")).resolves.toBe(false);
    expect(closeAgentRun).not.toHaveBeenCalled();
    expect(useClientStore.getState().workspaces[TICKET]?.active).toBe("chat");
  });
});

describe("closeChat for a development chat", () => {
  afterEach(() => resetChatTabDismissalsForTests());

  it("only hides the tab and selects the run's terminal", async () => {
    closeAgentRun.mockReset();
    closeView.mockClear();
    useChangesWorkspace.setState({ active: false });
    useTerminalStore.setState({
      sessions: { "session-t": session("session-t", "run-t") },
      sessionByRun: { "run-t": "session-t" },
    });
    useClientStore.setState({
      workspaces: { [TICKET]: { active: "chat", activeDocId: null, closedDocIds: [] } },
      activeByTask: { [TICKET]: "session-t" },
    });
    await expect(closeChat(TICKET, "run-t")).resolves.toBe(true);
    expect(closeAgentRun).not.toHaveBeenCalled();
    expect(useClientStore.getState().workspaces[TICKET]?.active).toBe("terminal");
    expect(closeView).toHaveBeenCalledWith("run-t");
  });
});
