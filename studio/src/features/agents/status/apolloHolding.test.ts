import { beforeEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient, studioApolloClient } from "../../../shared/apollo/client";
import { installDesktopGraphQlRuntime } from "../../../test/desktopGraphQlRuntime";
import type { AutomationAttemptRecord, RunRecord } from "./types";
import {
  applyAgentRunState,
  dropAutomationAttempt,
  isNewestAutomationAttempt,
  upsertAutomationAttempt,
  readAgentStatusHolding,
  replaceAgentStatusSnapshot,
  subscribeAgentStatusHolding,
  switchAgentStatusProject,
} from "./apolloHolding";

const PROJECT = "11111111-1111-1111-1111-111111111111";
const OTHER_PROJECT = "22222222-2222-2222-2222-222222222222";

function run(): RunRecord {
  return {
    agent_run_id: "run-1",
    project_id: PROJECT,
    task_id: "task-1",
    module_id: "module-1",
    agent: "codex",
    scope: "task",
    launch_state: "Implement",
    launch_model: "gpt-5",
    started_at: "2026-08-26T08:00:00Z",
    state: "working",
    effective_state: "working",
    updated_at: "2026-08-26T08:01:00Z",
    output_sequence: 3,
    last_output_at: "2026-08-26T08:01:00Z",
  };
}

describe("Apollo status holding", () => {
  beforeEach(async () => {
    installDesktopGraphQlRuntime();
    await resetStudioApolloClient();
  });

  it("normalizes snapshot runs and drops the previous project on switch", () => {
    switchAgentStatusProject(PROJECT);
    replaceAgentStatusSnapshot(PROJECT, [run()], []);

    expect(readAgentStatusHolding()).toMatchObject({
      projectId: PROJECT,
      runs: { "run-1": { state: "working", output_sequence: 3 } },
    });
    const cache = studioApolloClient().cache.extract() as Record<string, unknown>;
    expect(cache["AgentRuns:{\"id\":\"run-1\"}"]).toMatchObject({
      __typename: "AgentRuns",
      id: "run-1",
    });

    switchAgentStatusProject(OTHER_PROJECT);

    expect(readAgentStatusHolding()).toMatchObject({
      projectId: OTHER_PROJECT,
      runs: {},
    });
    const switched = studioApolloClient().cache.extract() as Record<string, unknown>;
    expect(switched["AgentRuns:{\"id\":\"run-1\"}"]).toBeUndefined();
  });

  it("applies an incremental state event only to a known run", () => {
    switchAgentStatusProject(PROJECT);
    replaceAgentStatusSnapshot(PROJECT, [run()], []);

    expect(
      applyAgentRunState(
        "run-1",
        "needs_input",
        "2026-08-26T08:02:00Z",
      ),
    ).toBe(true);
    expect(readAgentStatusHolding().runs["run-1"]).toMatchObject({
      state: "needs_input",
      effective_state: "needs_input",
    });
    expect(
      applyAgentRunState(
        "missing-run",
        "working",
        "2026-08-26T08:03:00Z",
      ),
    ).toBe(false);
  });

  it("drops a dismissed lineage only while the dismissed attempt is its newest", () => {
    switchAgentStatusProject(PROJECT);
    const source: AutomationAttemptRecord = {
      attempt_id: "attempt-1",
      root_attempt_id: "attempt-1",
      retry_of_attempt_id: null,
      work_item_id: "task-1",
      status: "failed",
      error: "chat_host_unavailable",
      failure: null,
      retryable: true,
      delivery_mode: null,
      agent_run_id: null,
      updated_at: "2026-12-08T10:00:00Z",
    };
    upsertAutomationAttempt(source);
    upsertAutomationAttempt({
      ...source,
      attempt_id: "attempt-2",
      retry_of_attempt_id: "attempt-1",
      status: "pending",
      updated_at: "2026-12-08T10:01:00Z",
    });

    expect(isNewestAutomationAttempt("attempt-1")).toBe(false);
    dropAutomationAttempt("attempt-1", "attempt-1");
    expect(readAgentStatusHolding().automationAttempts["attempt-1"]?.attempt_id).toBe("attempt-2");

    expect(isNewestAutomationAttempt("attempt-2")).toBe(true);
    dropAutomationAttempt("attempt-1", "attempt-2");
    expect(readAgentStatusHolding().automationAttempts["attempt-1"]).toBeUndefined();
  });

  it("adds each attempt as the newest without rewriting the rows already held", () => {
    switchAgentStatusProject(PROJECT);
    replaceAgentStatusSnapshot(PROJECT, [run()], []);
    const attempt = (root: string, taskId: string): AutomationAttemptRecord => ({
      attempt_id: root,
      root_attempt_id: root,
      retry_of_attempt_id: null,
      work_item_id: taskId,
      status: "failed",
      error: null,
      failure: null,
      retryable: true,
      delivery_mode: null,
      agent_run_id: null,
      updated_at: "2026-12-08T10:00:00Z",
    });
    upsertAutomationAttempt(attempt("root-1", "task-1"));
    upsertAutomationAttempt(attempt("root-2", "task-1"));
    const rows = () => studioApolloClient().cache.extract() as Record<string, unknown>;
    const heldRun = rows()['AgentRuns:{"id":"run-1"}'];
    const heldAttempt = rows()['AutomationAttemptStatus:{"rootAttemptId":"root-2"}'];
    let notified = 0;
    const stop = subscribeAgentStatusHolding(() => { notified += 1; });

    upsertAutomationAttempt({ ...attempt("root-1", "task-1"), attempt_id: "retry-1" });
    stop();

    expect(notified).toBe(1);
    expect(readAgentStatusHolding().automationByTask["task-1"]).toEqual(["root-2", "root-1"]);
    expect(readAgentStatusHolding().automationAttempts["root-1"]?.attempt_id).toBe("retry-1");
    expect(rows()['AgentRuns:{"id":"run-1"}']).toBe(heldRun);
    expect(rows()['AutomationAttemptStatus:{"rootAttemptId":"root-2"}']).toBe(heldAttempt);
  });
});
