import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { scratchBucketId, useTerminalStore, type SessionMeta } from "../agents/terminal";
import { useClientStore } from "../../state/clientStore";
import { closeChatTab } from "./closeChatTab";
import { resetChatTabDismissalsForTests } from "./chatTabDismissals";

const close = vi.hoisted(() => vi.fn(async () => {}));

vi.mock("../../runtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../runtime")>()),
  studioRuntime: () => ({ agentChat: { views: { close } } }),
}));

const bucket = scratchBucketId("module-1");

function session(sessionId: string, agentRunId: string): SessionMeta {
  return {
    sessionId,
    taskId: null,
    projectId: "project-1",
    moduleId: "module-1",
    agent: "codex",
    status: "ready",
    transport: "ready",
    isPlanning: false,
    isInstant: true,
    initialPrompt: null,
    agentRunId,
  };
}

/** Terminals A and B each with a chat tab; chat B is the selected tab. */
function showChatB(): void {
  useTerminalStore.setState({
    sessions: { "session-a": session("session-a", "run-a"), "session-b": session("session-b", "run-b") },
    sessionByRun: { "run-a": "session-a", "run-b": "session-b" },
  });
  useClientStore.setState({
    workspaces: { [bucket]: { active: "chat", activeDocId: null, closedDocIds: [] } },
    activeByTask: { [bucket]: "session-b" },
  });
}

describe("closeChatTab", () => {
  beforeEach(() => {
    close.mockClear();
    showChatB();
  });

  afterEach(() => resetChatTabDismissalsForTests());

  it("leaves the selection alone when the closed chat is not the selected one", () => {
    closeChatTab(bucket, "run-a");
    const workspace = useClientStore.getState();
    expect(workspace.workspaces[bucket]?.active).toBe("chat");
    expect(workspace.activeByTask[bucket]).toBe("session-b");
    expect(close).toHaveBeenCalledWith("run-a");
  });

  it("selects the run's terminal when the selected chat is closed", () => {
    closeChatTab(bucket, "run-b");
    const workspace = useClientStore.getState();
    expect(workspace.workspaces[bucket]?.active).toBe("terminal");
    expect(workspace.activeByTask[bucket]).toBe("session-b");
    expect(close).toHaveBeenCalledWith("run-b");
  });
});

describe("closeChatTab for a hosted chat", () => {
  it("changes nothing for a run with no terminal tab", () => {
    close.mockClear();
    useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
    useClientStore.setState({
      workspaces: {
        [bucket]: { active: "chat", activeDocId: null, closedDocIds: [], activeChatRunId: "chat-1" },
      },
    });
    expect(closeChatTab(bucket, "chat-1")).toBe(false);
    expect(useClientStore.getState().workspaces[bucket]?.active).toBe("chat");
    expect(close).not.toHaveBeenCalled();
  });
});
