import { describe, expect, it } from "vitest";

import { CHAT_RUN_HOST, TERMINAL_RUN_HOST } from "./holdingRunHost";
import { selectRunLifecycle, selectTaskAgentLifecycle } from "./selectors";
import type { AgentStatusData, RunRecord } from "./types";

function status(host: string, state: RunRecord["state"]): AgentStatusData {
  const run = {
    agent_run_id: "run", project_id: "project", task_id: "ticket", module_id: "module",
    agent: "claude", scope: "task", host, state, effective_state: state,
    started_at: "2026-08-15T12:00:00.000Z", updated_at: "2026-08-15T12:00:00.000Z",
  } as RunRecord;
  return {
    projectId: "project", runs: { run }, automationAttempts: {}, automationByTask: {},
  } as unknown as AgentStatusData;
}

describe("a run that asks permission", () => {
  it("needs the person in a chat, which waits until someone answers", () => {
    const asking = status(CHAT_RUN_HOST, "permission_required");
    expect(selectRunLifecycle(asking, "run")).toBe("attention");
    expect(selectTaskAgentLifecycle(asking, "ticket")).toBe("attention");
  });

  it("is only active in a terminal, whose own rules may settle it", () => {
    const asking = status(TERMINAL_RUN_HOST, "permission_required");
    expect(selectRunLifecycle(asking, "run")).toBe("active");
    expect(selectTaskAgentLifecycle(asking, "ticket")).toBe("active");
  });
});

it("reads every other state the same for both hosts, and an unknown run as idle", () => {
  for (const host of [CHAT_RUN_HOST, TERMINAL_RUN_HOST]) {
    expect(selectRunLifecycle(status(host, "needs_input"), "run")).toBe("attention");
    expect(selectRunLifecycle(status(host, "working"), "run")).toBe("active");
    expect(selectRunLifecycle(status(host, "working"), "other")).toBe("idle");
  }
});
