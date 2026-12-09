import { act } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { useModalStore } from "../modal/modalStore";
import { useTerminalStore } from "../../features/agents/terminal/internal/sessionStore";
import { useChangesWorkspace } from "../../features/agents/worktrees";
import { useClientStore } from "../../state/clientStore";
import { NATIVE_TERMINAL_CHORD_EVENT, subscribeNativeTerminalChords } from "./nativeTerminalChords";

const host = vi.hoisted(() => {
  const listeners = new Map<string, (event: unknown) => void>();
  return {
    listeners,
    listen: vi.fn(async (event: string, handler: (event: unknown) => void) => {
      listeners.set(event, handler);
      return () => listeners.delete(event);
    }),
    report: (handle: string, runId: string, chord: string) =>
      listeners.get(NATIVE_TERMINAL_CHORD_EVENT)?.({ payload: { handle, runId, chord } }),
  };
});
const navigation = vi.hoisted(() => ({ routeTaskWorkspaceTabChord: vi.fn(() => true) }));
const terminalApi = vi.hoisted(() => ({ terminateTerminal: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => {}), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: host.listen }));
vi.mock("../shell/ticket-workspace/selected-ticket/appNavigation", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../shell/ticket-workspace/selected-ticket/appNavigation")>()),
  ...navigation,
}));
vi.mock("../../features/agents/api/agentApi", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../features/agents/api/agentApi")>()),
  ...terminalApi,
}));

function showChat(active: "chat" | "terminal" = "chat"): void {
  useClientStore.setState({
    selectedTaskId: "story-1",
    selectedModuleId: "module-1",
    workspaces: { "story-1": { active, activeDocId: null, closedDocIds: [] } },
    activeByTask: { "story-1": "session-1" },
  });
}

describe("chords from a chat view", () => {
  let stop: () => void = () => {};

  beforeEach(async () => {
    vi.clearAllMocks();
    host.listeners.clear();
    useModalStore.setState({ modalStack: [] });
    useChangesWorkspace.setState({ active: false });
    useTerminalStore.setState({
      sessions: {
        "session-1": {
          sessionId: "session-1",
          taskId: "story-1",
          projectId: "project-1",
          moduleId: "module-1",
          agent: "codex",
          status: "ready",
          transport: "ready",
          isPlanning: false,
          isInstant: true,
          initialPrompt: null,
          agentRunId: "run-1",
        },
      },
      sessionByRun: { "run-1": "session-1" },
    });
    showChat();
    stop();
    stop = subscribeNativeTerminalChords();
    await act(async () => {});
  });

  it("closes only the chat tab on Command-W, never the run's terminal", () => {
    act(() => host.report("agent-chat-run-1", "run-1", "close-tab"));
    expect(useClientStore.getState().workspaces["story-1"]?.active).toBe("terminal");
    expect(terminalApi.terminateTerminal).not.toHaveBeenCalled();
  });

  it("ignores Command-W from a chat that is not the selected chat", () => {
    act(() => host.report("agent-chat-run-2", "run-2", "close-tab"));
    expect(useClientStore.getState().workspaces["story-1"]?.active).toBe("chat");
    showChat("terminal");
    act(() => host.report("agent-chat-run-1", "run-1", "close-tab"));
    expect(useClientStore.getState().workspaces["story-1"]?.active).toBe("terminal");
    expect(terminalApi.terminateTerminal).not.toHaveBeenCalled();
  });

  it("moves along the workspace tabs on Command-arrow", () => {
    act(() => host.report("agent-chat-run-1", "run-1", "workspace-tab-previous"));
    act(() => host.report("agent-chat-run-1", "run-1", "workspace-tab-next"));
    expect(navigation.routeTaskWorkspaceTabChord.mock.calls).toEqual([
      ["workspace-tab-previous"],
      ["workspace-tab-next"],
    ]);
  });

  it("zooms Studio on Command-plus, Command-minus and Command-0 from the selected chat", () => {
    const keys: string[] = [];
    const record = (event: KeyboardEvent) => {
      if (event.metaKey) keys.push(event.key);
    };
    window.addEventListener("keydown", record);
    try {
      act(() => host.report("agent-chat-run-1", "run-1", "zoom-in"));
      act(() => host.report("agent-chat-run-1", "run-1", "zoom-out"));
      act(() => host.report("agent-chat-run-1", "run-1", "zoom-reset"));
      // Another run's chat, a chat that is not shown, or an open modal: no zoom.
      act(() => host.report("agent-chat-run-2", "run-2", "zoom-in"));
      showChat("terminal");
      act(() => host.report("agent-chat-run-1", "run-1", "zoom-in"));
      showChat();
      useModalStore.setState({ modalStack: [{ type: "settings" } as never] });
      act(() => host.report("agent-chat-run-1", "run-1", "zoom-in"));
    } finally {
      window.removeEventListener("keydown", record);
    }
    expect(keys).toEqual(["+", "-", "0"]);
    expect(useClientStore.getState().workspaces["story-1"]?.active).toBe("chat");
  });

  it("ignores chat chords while a modal is open", () => {
    useModalStore.setState({ modalStack: [{ type: "settings" } as never] });
    act(() => host.report("agent-chat-run-1", "run-1", "close-tab"));
    act(() => host.report("agent-chat-run-1", "run-1", "workspace-tab-next"));
    expect(useClientStore.getState().workspaces["story-1"]?.active).toBe("chat");
    expect(navigation.routeTaskWorkspaceTabChord).not.toHaveBeenCalled();
  });
});
