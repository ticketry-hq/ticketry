import { describe, expect, it } from "vitest";

import type { AgentStatusData, RunRecord } from "../status";
import { scratchBucketId } from "./internal/sessionStore";
import { assertTerminalHostedRun, ChatRunAttachRefused } from "./internal/attachRunHost";
import {
  excludeResumableTerminalRuns,
  selectWorkspaceTerminalRuns,
} from "./runTabRestoration";

function run(agentRunId: string, providerSessionId: string): RunRecord {
  return {
    agent_run_id: agentRunId,
    project_id: "project-1",
    task_id: "story-1",
    module_id: "module-1",
    agent: "codex",
    provider_session_id: providerSessionId,
    scope: "task",
    state: "working",
    updated_at: "2026-09-02T12:00:00Z",
  };
}

describe("terminal tab restoration", () => {
  it("rejects resumable rows and stale predecessors of a live successor", () => {
    const runs = [
      run("stopped-a", "conversation-a"),
      run("stopped-b", "conversation-b"),
      run("stale-source", "conversation-live"),
      run("live-successor", "conversation-live"),
    ];
    const stopped = new Set(["stopped-a", "stopped-b"]);

    expect(excludeResumableTerminalRuns(runs, stopped)).toEqual([
      run("live-successor", "conversation-live"),
    ]);
  });
});

describe("chat runs are never terminal tabs", () => {
  const instant = (id: string, host: string): RunRecord => ({
    ...run(id, `provider-${id}`),
    task_id: null,
    scope: "instant",
    host,
  });
  const holding = {
    projectId: "project-1",
    runs: {
      "term-1": instant("term-1", "terminal"),
      "chat-1": instant("chat-1", "t3_thread"),
    },
    automationAttempts: {},
    automationByTask: {},
  } as unknown as AgentStatusData;

  it("restores only the terminal run in a scratch workspace", () => {
    expect(
      selectWorkspaceTerminalRuns(holding, scratchBucketId("module-1"), "project-1", "module-1")
        .map((record) => record.agent_run_id),
    ).toEqual(["term-1"]);
  });

  it("refuses to attach a terminal to a chat run", () => {
    expect(() => assertTerminalHostedRun(instant("chat-1", "t3_thread")))
      .toThrow(ChatRunAttachRefused);
    expect(() => assertTerminalHostedRun(instant("term-1", "terminal"))).not.toThrow();
  });
});
