import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useTerminalStore } from "../../features/agents/terminal/appNavigation";
import { useChangesWorkspace } from "../../features/agents/worktrees";
import type { WorkspaceTabIdentity } from "../../features/workspace-tabs/types";
import { publishRenderedTabOrder } from "../../features/workspace-tabs/renderedTabOrder";
import { useClientStore } from "../../state/clientStore";
import { closeActiveWorkspaceChat } from "./chatNavigation";
import { closeActiveWorkspaceTerminal } from "./sharedNavigation";
import { useGlobalKeymap } from "./useGlobalKeymap";

const chat = vi.hoisted(() => ({ closeChat: vi.fn(async () => true) }));
const terminal = vi.hoisted(() => ({ closeTerminalTab: vi.fn(async () => {}) }));

vi.mock("../../features/agent-chat", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../features/agent-chat")>()),
  ...chat,
}));
vi.mock("../shell/ticket-workspace/selected-ticket/appNavigation", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../shell/ticket-workspace/selected-ticket/appNavigation")>()),
  ...terminal,
}));

const DETAILS: WorkspaceTabIdentity = { kind: "details" };
let unpublish = () => {};

function selectChat(runId: string, rendered: readonly WorkspaceTabIdentity[], terminalSession?: string): void {
  useClientStore.setState({
    selectedTaskId: "story-1",
    selectedModuleId: "module-1",
    workspaces: {
      "story-1": { active: "chat", activeDocId: null, closedDocIds: [], activeChatRunId: runId },
    },
    activeByTask: terminalSession ? { "story-1": terminalSession } : {},
  });
  unpublish = publishRenderedTabOrder("story-1", rendered);
}

function showHostedChat(runId: string): void {
  selectChat(runId, [DETAILS, { kind: "chat", id: runId }]);
}

describe("closing the selected chat from the keyboard", () => {
  beforeEach(() => {
    chat.closeChat.mockClear();
    terminal.closeTerminalTab.mockClear();
    useChangesWorkspace.setState({ active: false });
  });

  afterEach(() => unpublish());

  it("a pressed page Command-W and a pressed q each reach the one chat-close action for a hosted chat", () => {
    const keymap = renderHook(() => useGlobalKeymap());
    try {
      showHostedChat("chat-1");
      const commandW = new KeyboardEvent("keydown", { key: "w", metaKey: true, bubbles: true, cancelable: true });
      window.dispatchEvent(commandW);
      expect(chat.closeChat).toHaveBeenCalledTimes(1);
      expect(chat.closeChat).toHaveBeenLastCalledWith("story-1", "chat-1");
      expect(commandW.defaultPrevented).toBe(true);
      const q = new KeyboardEvent("keydown", { key: "q", bubbles: true, cancelable: true });
      window.dispatchEvent(q);
      expect(chat.closeChat).toHaveBeenCalledTimes(2);
      expect(chat.closeChat).toHaveBeenLastCalledWith("story-1", "chat-1");
    } finally {
      keymap.unmount();
    }
  });

  it("the chat view's Command-W reaches it only for the chat that reported it", () => {
    showHostedChat("chat-1");
    expect(closeActiveWorkspaceChat("chat-2")).toBe(false);
    expect(chat.closeChat).not.toHaveBeenCalled();
    expect(closeActiveWorkspaceChat("chat-1")).toBe(true);
    expect(chat.closeChat).toHaveBeenCalledWith("story-1", "chat-1");
  });

  it("does not reach a chat while Changes owns the window", () => {
    showHostedChat("chat-1");
    useChangesWorkspace.setState({ active: true });
    expect(closeActiveWorkspaceChat()).toBe(false);
    expect(chat.closeChat).not.toHaveBeenCalled();
  });

  it("a selected chat whose tab left the strip is not closed; the terminal shown instead is", () => {
    // Chat R ended and its tab dropped, so the strip falls back to terminal T.
    useTerminalStore.setState((state) => ({
      sessions: { ...state.sessions, "session-t": { ...state.sessions["session-t"], agentRunId: "run-t" } as never },
    }));
    selectChat("chat-r", [DETAILS, { kind: "terminal", id: "session-t" }, { kind: "chat", id: "chat-s" }], "session-t");
    expect(closeActiveWorkspaceChat()).toBe(false);
    expect(chat.closeChat).not.toHaveBeenCalled();
    expect(closeActiveWorkspaceTerminal()).toBe(true);
    expect(terminal.closeTerminalTab).toHaveBeenCalledWith("session-t", "story-1");
  });

  it("a development chat whose terminal closed is not sent a hosted close", () => {
    // Its tab went with its terminal; the strip shows Details.
    selectChat("dev-chat", [DETAILS]);
    expect(closeActiveWorkspaceChat()).toBe(false);
    expect(closeActiveWorkspaceTerminal()).toBe(false);
    expect(chat.closeChat).not.toHaveBeenCalled();
    expect(terminal.closeTerminalTab).not.toHaveBeenCalled();
  });

  it("a shown chat is not closed through the terminal path", () => {
    selectChat("chat-1", [DETAILS, { kind: "terminal", id: "session-t" }, { kind: "chat", id: "chat-1" }], "session-t");
    expect(closeActiveWorkspaceTerminal()).toBe(false);
    expect(terminal.closeTerminalTab).not.toHaveBeenCalled();
  });
});
