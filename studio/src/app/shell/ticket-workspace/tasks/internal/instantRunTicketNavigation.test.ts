import { renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  scratchBucketId,
  useTerminalStore,
  type SessionMeta,
} from "../../../../../features/agents/terminal";
import { TEMP_TASK_ID, type TabKind } from "../../../../../features/agents/types";
import { useClientStore } from "../../../../../state/clientStore";
import { useClosingChats } from "../../../../../features/agent-chat/closingChats";
import {
  currentPlanningRowId,
  instantRunPlanningRowId,
  selectPlanningRowId,
  useSelectedInstantRunId,
  useSelectedPlanningRowId,
} from "./instantRunTicketNavigation";

const listed = vi.hoisted(() => ({
  hosted: new Set<string>(),
  acknowledge: vi.fn(async (_runId: string) => {}),
}));

vi.mock("../../../../../features/agents/terminal", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../../features/agents/terminal")>()),
  instantRunTicketFor: (runId: string) =>
    listed.hosted.has(runId) ? { host: "t3_thread", outsideActivityAt: "2026-12-08T01:00:00Z" } : null,
  acknowledgeChatOutsideActivity: listed.acknowledge,
}));

const session: SessionMeta = {
  sessionId: "session-1",
  taskId: null,
  projectId: "project-1",
  moduleId: "module-1",
  agent: "codex",
  status: "ready",
  transport: "ready",
  isPlanning: false,
  isInstant: true,
  initialPrompt: null,
  agentRunId: "run-1",
};

function showConversation(active: TabKind): void {
  const bucket = scratchBucketId("module-1");
  useClientStore.setState({
    selectedModuleId: "module-1",
    selectedTaskId: TEMP_TASK_ID,
    workspaces: { [bucket]: { active, activeDocId: null, closedDocIds: [] } },
    activeByTask: { [bucket]: "session-1" },
  });
}

describe("Conversation row selection follows the run's chat tab", () => {
  beforeEach(() => {
    useTerminalStore.setState({
      sessions: { "session-1": session },
      sessionByRun: { "run-1": "session-1" },
    });
  });

  it("keeps the Conversation row selected while its chat tab is shown", () => {
    for (const active of ["terminal", "chat"] as const) {
      showConversation(active);
      expect(currentPlanningRowId()).toBe(instantRunPlanningRowId("run-1"));
      expect(renderHook(() => useSelectedPlanningRowId()).result.current)
        .toBe(instantRunPlanningRowId("run-1"));
      expect(renderHook(() => useSelectedInstantRunId()).result.current).toBe("run-1");
    }
  });

  it("drops the row when neither of the run's tabs is shown", () => {
    showConversation("details");
    expect(currentPlanningRowId()).toBe(TEMP_TASK_ID);
    expect(renderHook(() => useSelectedInstantRunId()).result.current).toBeNull();
  });
});

describe("a hosted chat row", () => {
  const bucket = scratchBucketId("module-1");

  beforeEach(() => {
    listed.hosted = new Set(["chat-1"]);
    listed.acknowledge.mockClear();
    useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
    useClientStore.setState({
      selectedModuleId: "module-1",
      selectedTaskId: "task-1",
      workspaces: {},
      activeByTask: {},
    });
  });

  it("is only previewed by a keyboard move, and opened by a click; neither clears its mark here", () => {
    selectPlanningRowId(instantRunPlanningRowId("chat-1"), { focusTerminal: false });
    expect(useClientStore.getState().workspaces[bucket]).toMatchObject({
      active: "chat", activeChatRunId: "chat-1", chatPreview: true,
    });
    selectPlanningRowId(instantRunPlanningRowId("chat-1"));
    expect(useClientStore.getState().workspaces[bucket]?.chatPreview).toBe(false);
    expect(listed.acknowledge).not.toHaveBeenCalled();
  });

  it("is neither opened nor previewed while its close is in flight", () => {
    useClosingChats.setState({ closing: { "chat-1": true } });
    try {
      selectPlanningRowId(instantRunPlanningRowId("chat-1"), { focusTerminal: false });
      selectPlanningRowId(instantRunPlanningRowId("chat-1"));
      expect(useClientStore.getState().selectedTaskId).toBe("task-1");
      expect(useClientStore.getState().workspaces[bucket]).toBeUndefined();
    } finally {
      useClosingChats.setState({ closing: {} });
    }
  });

  it("stays the selected row while listed, and falls back to Details' row once it is not", () => {
    useClientStore.setState({
      selectedTaskId: TEMP_TASK_ID,
      workspaces: { [bucket]: {
        active: "chat", activeDocId: null, closedDocIds: [], activeChatRunId: "chat-1",
      } },
    });
    expect(currentPlanningRowId()).toBe(instantRunPlanningRowId("chat-1"));
    listed.hosted = new Set();
    expect(currentPlanningRowId()).toBe(TEMP_TASK_ID);
    expect(renderHook(() => useSelectedInstantRunId()).result.current).toBeNull();
  });
});
