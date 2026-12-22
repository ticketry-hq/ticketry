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

  it("shows the live run once a replacement starts, and the latest after all end", () => {
    const replaced = selectTaskChatRuns(holding(
      run("run-1", { state: "exited" }),
      run("run-2"),
    ), TASK);
    expect(replaced.map((entry) => entry.runId)).toEqual(["run-2"]);
    const ended = selectTaskChatRuns(holding(
      run("run-1", { state: "exited" }),
      run("run-2", { state: "lost" }),
    ), TASK);
    expect(ended).toEqual([{
      runId: "run-2", ended: true, endKind: "lost", outsideActivityAt: null,
    }]);
  });

  it("gives a closed run no tab and never brings an older ended run back in its place", () => {
    const latestClosed = selectTaskChatRuns(holding(
      run("run-1", { state: "exited" }),
      run("run-2", { state: "lost", closed_at: "2026-12-08T11:00:00Z" }),
    ), TASK);
    expect(latestClosed).toEqual([]);
    const olderClosed = selectTaskChatRuns(holding(
      run("run-1", { state: "exited", closed_at: "2026-12-08T11:00:00Z" }),
      run("run-2", { state: "lost" }),
    ), TASK);
    expect(olderClosed.map((entry) => entry.runId)).toEqual(["run-2"]);
    const liveBesideClosed = selectTaskChatRuns(holding(
      run("run-1"),
      run("run-2", { state: "exited", closed_at: "2026-12-08T11:00:00Z" }),
    ), TASK);
    expect(liveBesideClosed.map((entry) => entry.runId)).toEqual(["run-1"]);
    const allClosed = selectTaskChatRuns(holding(
      run("run-1", { state: "exited", closed_at: "2026-12-08T11:00:00Z" }),
      run("run-2", { state: "lost", closed_at: "2026-12-08T11:01:00Z" }),
    ), TASK);
    expect(allClosed).toEqual([]);
    expect(chatTabsFor({ ...none, taskChatRuns: allClosed }).size).toBe(0);
  });

  it("restores every reopened ended chat beside live runs and ignores closed predecessors", () => {
    const reopened = "2026-12-10T10:00:00Z";
    const outside = "2026-12-10T10:03:00Z";
    const history = [
      run("run-1", { state: "exited", reopened_at: reopened, outside_activity_at: outside }),
      run("run-2", { state: "exited", reopened_at: reopened }),
      run("run-3", { state: "exited" }),
      run("run-4", { state: "exited", reopened_at: reopened, closed_at: "2026-12-10T10:20:00Z" }),
    ];
    const noLive = selectTaskChatRuns(holding(), TASK, history);
    expect(noLive.map(({ runId }) => runId)).toEqual(["run-1", "run-2"]);
    expect(noLive[0]?.outsideActivityAt).toBe(outside);
    expect(selectTaskChatRuns(holding(run("run-5")), TASK, history).map(({ runId }) => runId))
      .toEqual(["run-1", "run-2", "run-5"]);
  });

  it("names a ticket's Chat tab after its ticket", () => {
    const runs = selectTaskChatRuns(holding(run("run-1")), TASK);
    const tabs = chatTabsFor({ ...none, taskChatRuns: runs, ticketTitle: "Fix resize" });
    expect(tabs.get("run-1")?.label).toBe("Fix resize");
  });
});
