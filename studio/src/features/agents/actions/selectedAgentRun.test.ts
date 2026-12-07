import { beforeEach, describe, expect, it } from "vitest";
import { scratchBucketId, useTerminalStore, type SessionMeta } from "../terminal";
import { TEMP_TASK_ID, type TabKind } from "../types";
import { useClientStore } from "../../../state/clientStore";
import { readSelectedAgentRunId, selectedRunSession } from "./selectedAgentRun";

const session: SessionMeta = {
  sessionId: "session-a",
  taskId: null,
  projectId: "project-1",
  moduleId: "module-1",
  agent: "codex",
  status: "ready",
  transport: "ready",
  isPlanning: false,
  isInstant: true,
  initialPrompt: null,
  agentRunId: "run-a",
};

function show(active: TabKind): void {
  const bucket = scratchBucketId("module-1");
  useClientStore.setState({
    selectedModuleId: "module-1",
    selectedTaskId: TEMP_TASK_ID,
    workspaces: { [bucket]: { active, activeDocId: null, closedDocIds: [] } },
    activeByTask: { [bucket]: "session-a" },
  });
}

describe("the selected agent run", () => {
  beforeEach(() => {
    useTerminalStore.setState({
      sessions: { "session-a": session },
      sessionByRun: { "run-a": "session-a" },
    });
  });

  it("is the run whose terminal tab is shown", () => {
    show("terminal");
    expect(readSelectedAgentRunId()).toBe("run-a");
    expect(selectedRunSession()?.sessionId).toBe("session-a");
  });

  it("stays the run while its chat tab is shown, but its terminal is not the input target", () => {
    show("chat");
    expect(readSelectedAgentRunId()).toBe("run-a");
    expect(selectedRunSession()).toBeNull();
  });

  it("is the shown chat's own run, not the terminal Conversation selected before it", () => {
    show("chat");
    const bucket = scratchBucketId("module-1");
    useClientStore.setState((state) => ({
      workspaces: {
        [bucket]: { ...state.workspaces[bucket]!, activeChatRunId: "hosted-chat" },
      },
    }));
    expect(readSelectedAgentRunId()).toBe("hosted-chat");

    useClientStore.setState({ activeByTask: {} });
    expect(readSelectedAgentRunId()).toBe("hosted-chat");
  });

  it("is none while another tab kind is shown", () => {
    show("details");
    expect(readSelectedAgentRunId()).toBeNull();
    expect(selectedRunSession()).toBeNull();
  });
});
