import { beforeEach, describe, expect, it, vi } from "vitest";

import { studioApolloClient } from "../../../../shared/apollo/client";
import {
  readAgentStatusHolding,
  replaceAgentStatusSnapshot,
  switchAgentStatusProject,
  writeAgentRunHostFacts,
} from "../apolloHolding";
import {
  lifecycleStatusFrame,
  statusRunHolding,
  terminalActivityStatusFrame,
} from "../testing/durableStatusFrames";
import type { RunRecord } from "../types";
import { applyRunStatusFrame } from "./runStatusHolding";

vi.mock("./terminalInvalidation", async (importOriginal) => ({
  ...(await importOriginal<typeof import("./terminalInvalidation")>()),
  refreshTerminalHoldingsAfterWrite: vi.fn(async () => {}),
}));

const ENDED_AT = "2026-12-08T10:05:00.000Z";
const CLOSED_AT = "2026-12-08T10:06:00.000Z";

const chat: RunRecord = {
  agent_run_id: "chat-run-1",
  project_id: "project-1",
  task_id: "task-1",
  module_id: "module-1",
  agent: "claude",
  scope: "task",
  launch_state: null,
  launch_model: null,
  stage_skill_availability: null,
  started_at: "2026-12-08T10:00:00.000Z",
  state: "exited",
  effective_state: "exited",
  attention_reason: null,
  updated_at: ENDED_AT,
  provider_session_id: null,
  output_sequence: 0,
  last_output_at: null,
  host: "t3_thread",
  outside_activity_at: null,
  closed_at: null,
};

const options = { projectId: "project-1", agentRunId: "chat-run-1" };

describe("a ticket chat's close on the status stream", () => {
  beforeEach(async () => {
    await studioApolloClient().clearStore();
    switchAgentStatusProject("project-1");
    replaceAgentStatusSnapshot("project-1", [chat], []);
  });

  it("the close frame restores the mark a frame from before the close wiped", () => {
    // The close's own result marks the held run at once.
    writeAgentRunHostFacts("chat-run-1", { outside_activity_at: null, closed_at: CLOSED_AT });
    // A frame committed before the close, delivered after its answer.
    const early = lifecycleStatusFrame({ ...options, at: ENDED_AT, cursor: 7, state: "exited" });
    applyRunStatusFrame({
      ...early,
      payload: { ...early.payload, run: statusRunHolding({ ...chat, updated_at: "2026-12-08T10:05:30.000Z" }) },
    });
    // The close's frame follows it in the stream.
    applyRunStatusFrame(terminalActivityStatusFrame({
      ...options,
      at: CLOSED_AT,
      cursor: 8,
      run: statusRunHolding({ ...chat, closed_at: CLOSED_AT }),
    }));
    expect(readAgentStatusHolding().runs["chat-run-1"]).toMatchObject({ closed_at: CLOSED_AT });
  });

  it("another window learns the close from the frame alone", () => {
    applyRunStatusFrame(terminalActivityStatusFrame({
      ...options,
      at: CLOSED_AT,
      cursor: 8,
      run: statusRunHolding({ ...chat, closed_at: CLOSED_AT }),
    }));
    expect(readAgentStatusHolding().runs["chat-run-1"]).toMatchObject({ closed_at: CLOSED_AT });
  });

  it("keeps a committed reopen when stale close and lifecycle frames arrive", () => {
    const reopenedAt = "2026-12-08T10:07:00.000Z";
    writeAgentRunHostFacts("chat-run-1", { closed_at: null, reopened_at: reopenedAt });
    applyRunStatusFrame(terminalActivityStatusFrame({
      ...options, at: CLOSED_AT, cursor: 8,
      run: statusRunHolding({ ...chat, closed_at: CLOSED_AT }),
    }));
    const lateLifecycle = lifecycleStatusFrame({ ...options, at: ENDED_AT, cursor: 9, state: "exited" });
    applyRunStatusFrame({
      ...lateLifecycle,
      payload: {
        ...lateLifecycle.payload,
        run: statusRunHolding({ ...chat, updated_at: "2026-12-08T10:05:55.000Z", closed_at: CLOSED_AT }),
      },
    });
    expect(readAgentStatusHolding().runs["chat-run-1"]).toMatchObject({
      closed_at: null, reopened_at: reopenedAt,
    });
  });
});
