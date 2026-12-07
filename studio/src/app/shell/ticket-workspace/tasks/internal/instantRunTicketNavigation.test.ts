import { renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import {
  scratchBucketId,
  useTerminalStore,
  type SessionMeta,
} from "../../../../../features/agents/terminal";
import { TEMP_TASK_ID, type TabKind } from "../../../../../features/agents/types";
import { useClientStore } from "../../../../../state/clientStore";
import {
  currentPlanningRowId,
  instantRunPlanningRowId,
  useSelectedInstantRunId,
  useSelectedPlanningRowId,
} from "./instantRunTicketNavigation";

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
