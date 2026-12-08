import { afterEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient } from "../../../shared/apollo/client";
import { useAgentStatusStore } from "../status/testStore";
import type { RunRecord } from "../status";
import { liveChatRunOn } from "./liveChatIncumbent";

const TASK = "task-1";

function run(overrides: Partial<RunRecord> = {}): RunRecord {
  return {
    agent_run_id: "chat-run",
    project_id: "project-1",
    task_id: TASK,
    module_id: "module-1",
    agent: "codex",
    scope: "task",
    host: "t3_thread",
    state: "working",
    attention_reason: null,
    started_at: "2026-12-08T10:00:00Z",
    updated_at: "2026-12-08T10:01:00Z",
    ...overrides,
  };
}

function hold(record: RunRecord): void {
  useAgentStatusStore.getState().switchProject("project-1");
  useAgentStatusStore.getState().upsertRun(record);
}

describe("the live chat run a refused launch must end first", () => {
  afterEach(async () => resetStudioApolloClient());

  it("names the ticket's own live chat run", () => {
    hold(run());
    expect(liveChatRunOn(TASK)).toBe("chat-run");
  });

  it("ignores a chat Conversation that only names the ticket", () => {
    hold(run({ scope: "instant" }));
    expect(liveChatRunOn(TASK)).toBeNull();
  });

  it("ignores a terminal run and an ended chat run", () => {
    hold(run({ agent_run_id: "terminal-run", host: "terminal" }));
    hold(run({ agent_run_id: "ended-run", state: "exited" }));
    expect(liveChatRunOn(TASK)).toBeNull();
  });
});
