import { render } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";

import { useAgentStatusStore } from "../../features/agents/status/testStore";
import type { RunRecord } from "../../features/agents/status";
import { useTerminalStore } from "../../features/agents/terminal";
import { useStudioStore } from "../../features/projects/store";
import { ProjectRunTerminalTabBridge } from "./ProjectRunTerminalTabBridge";

function liveRun(agentRunId: string, host: string): RunRecord {
  return {
    agent_run_id: agentRunId,
    project_id: "project-1",
    task_id: "story-1",
    module_id: "module-1",
    agent: "claude",
    scope: "task",
    state: "working",
    host,
    started_at: "2026-12-08T12:00:00Z",
    updated_at: "2026-12-08T12:00:00Z",
  };
}

describe("ProjectRunTerminalTabBridge", () => {
  beforeEach(() => {
    localStorage.clear();
    useStudioStore.setState({ selectedProjectId: "project-1" });
    useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
  });

  it("launching a chat run beside a terminal run opens a tab only for the terminal run", () => {
    useAgentStatusStore.setState({
      projectId: "project-1",
      runs: {
        "chat-1": liveRun("chat-1", "t3_thread"),
        "term-1": liveRun("term-1", "terminal"),
      },
      automationAttempts: {},
      automationByTask: {},
    });

    expect(() => render(<ProjectRunTerminalTabBridge />)).not.toThrow();

    const { sessionByRun } = useTerminalStore.getState();
    expect(sessionByRun["chat-1"]).toBeUndefined();
    expect(sessionByRun["term-1"]).toBeDefined();
  });
});
