import { beforeEach, describe, expect, it, vi } from "vitest";

import type { RunRecord } from "../types";
import { applyRunStatusFact } from "./runStatusHolding";

const holding = vi.hoisted(() => ({
  knownRuns: new Set<string>(),
  refreshes: 0,
}));

vi.mock("../apolloHolding", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../apolloHolding")>()),
  applyAgentRunActivity: vi.fn((run: RunRecord) => holding.knownRuns.has(run.agent_run_id)),
}));

vi.mock("./terminalInvalidation", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./terminalInvalidation")>()),
  refreshTerminalHoldings: vi.fn(async () => {
    holding.refreshes += 1;
  }),
}));

function run(host: string): RunRecord {
  return {
    agent_run_id: "run-1",
    project_id: "project-1",
    task_id: null,
    module_id: "module-1",
    agent: "claude",
    scope: "instant",
    launch_state: null,
    launch_model: null,
    stage_skill_availability: null,
    started_at: "2026-12-08T10:00:00.000Z",
    state: "exited",
    effective_state: "exited",
    updated_at: "2026-12-08T10:05:00.000Z",
    provider_session_id: null,
    host,
    outside_activity_at: "2026-12-08T10:06:00.000Z",
  } as RunRecord;
}

describe("run activity facts", () => {
  beforeEach(() => {
    holding.knownRuns = new Set();
    holding.refreshes = 0;
  });

  it("an ended chat's outside activity re-reads the Conversations list instead of resyncing", () => {
    expect(applyRunStatusFact({ family: "agent_run_activity", run: run("t3_thread") }))
      .toBe("applied");
    expect(holding.refreshes).toBe(1);
  });

  it("a terminal run the holding does not know still asks for a resync", () => {
    expect(applyRunStatusFact({ family: "agent_run_activity", run: run("terminal") }))
      .toBe("unknown_run");
    expect(holding.refreshes).toBe(0);
  });

  it("a rename re-reads the Conversations list, whichever host the conversation runs on", () => {
    holding.knownRuns.add("run-1");
    expect(applyRunStatusFact({ family: "agent_run_activity", run: run("terminal"), renamed: true }))
      .toBe("applied");
    expect(holding.refreshes).toBe(1);
  });

  it("a known terminal run's activity applies without a list read", () => {
    holding.knownRuns.add("run-1");
    expect(applyRunStatusFact({ family: "agent_run_activity", run: run("terminal") }))
      .toBe("applied");
    expect(holding.refreshes).toBe(0);
  });
});
