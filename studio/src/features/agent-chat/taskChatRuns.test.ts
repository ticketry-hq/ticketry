import { describe, expect, it } from "vitest";
import type { AgentStatusData, RunRecord } from "../agents/status";
import { chatTabsFor, type ChatTabSources } from "./chatTabModel";
import { selectTaskChatRuns } from "./taskChatRuns";

const TASK = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";

function run(id: string, overrides: Partial<RunRecord> = {}): RunRecord {
  return {
    agent_run_id: id,
    task_id: TASK.replace(/-/g, ""),
    module_id: "module-1",
    scope: "task",
    host: "t3_thread",
    state: "working",
    started_at: `2026-12-08T10:0${id.slice(-1)}:00Z`,
    updated_at: "2026-12-08T10:00:00Z",
    ...overrides,
  };
}

function holding(...runs: RunRecord[]): AgentStatusData {
  return {
    projectId: "project-1",
    runs: Object.fromEntries(runs.map((entry) => [entry.agent_run_id, entry])),
    automationAttempts: {},
    automationByTask: {},
    stallEpoch: 0,
  };
}

const none: ChatTabSources = {
  available: true,
  terminalTabs: [],
  hasDevThread: () => false,
  dismissed: new Set(),
  conversationRunId: null,
  tickets: [],
};

describe("a ticket's chat runs", () => {
  it("gives one chat run one Chat tab, with no terminal tab", () => {
    const runs = selectTaskChatRuns(holding(run("run-1")), TASK);
    const tabs = chatTabsFor({ ...none, taskChatRuns: runs });
    expect([...tabs.values()]).toEqual([{
      runId: "run-1",
      hosted: true,
      terminalSessionId: null,
      label: "Chat",
      ticketChatName: "Chat run-1",
      ended: false,
      endKind: null,
      outsideActivityAt: null,
    }]);
  });

  it("keeps only terminal runs, other tickets and other scopes out", () => {
    const runs = selectTaskChatRuns(holding(
      run("run-1", { host: "terminal" }),
      run("run-2", { task_id: "other" }),
      run("run-3", { scope: "instant" }),
    ), TASK);
    expect(runs).toEqual([]);
  });

  it("keeps ended, waiting and workflow chats distinct through a live snapshot refresh", () => {
    const exited = run("run-1", { state: "exited", workflow_chat: true });
    const waiting = run("run-2", { state: "needs_input" });
    const runs = selectTaskChatRuns(holding(waiting), TASK, [exited]);
    expect(runs).toMatchObject([
      { runId: "run-1", ended: true, workflowChat: true, needsAttention: false },
      { runId: "run-2", ended: false, workflowChat: false, needsAttention: true },
    ]);
    const tabs = chatTabsFor({ ...none, taskChatRuns: runs });
    expect([...tabs.values()].map((tab) => tab.ticketChatName)).toEqual([
      "Chat run-1 · Workflow", "Chat run-2",
    ]);
  });

  it("gives a closed run no tab and never falls back to it", () => {
    const fallback = selectTaskChatRuns(holding(
      run("run-1", { state: "exited" }),
      run("run-2", { state: "lost", closed_at: "2026-12-08T11:00:00Z" }),
    ), TASK);
    expect(fallback.map((entry) => entry.runId)).toEqual(["run-1"]);
    const allClosed = selectTaskChatRuns(holding(
      run("run-1", { state: "exited", closed_at: "2026-12-08T11:00:00Z" }),
      run("run-2", { state: "lost", closed_at: "2026-12-08T11:01:00Z" }),
    ), TASK);
    expect(allClosed).toEqual([]);
    expect(chatTabsFor({ ...none, taskChatRuns: allClosed }).size).toBe(0);
  });

  it("names a ticket's Chat tab after its ticket", () => {
    const runs = selectTaskChatRuns(holding(run("run-1")), TASK);
    const tabs = chatTabsFor({ ...none, taskChatRuns: runs, ticketTitle: "Fix resize" });
    expect(tabs.get("run-1")?.label).toBe("Fix resize");
  });
});
