import { render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient } from "../../../shared/apollo/client";
import { useAgentStatusStore } from "../status/testStore";
import type { RunRecord } from "../status";
import { ChatMcpAttentionAction } from "./ChatMcpAttentionAction";

const TASK = "task-1";

function chatRun(overrides: Partial<RunRecord> = {}): RunRecord {
  return {
    agent_run_id: "chat-run",
    project_id: "project-1",
    task_id: TASK,
    module_id: "module-1",
    agent: "claude",
    scope: "task",
    host: "t3_thread",
    state: "turn_complete",
    attention_reason: "ticketry_mcp_unreached",
    started_at: "2026-12-08T10:00:00Z",
    updated_at: "2026-12-08T10:01:00Z",
    ...overrides,
  };
}

describe("chat agent that has not reached Ticketry", () => {
  afterEach(async () => resetStudioApolloClient());

  it("shows the warning with End for a live chat run with the reason", () => {
    useAgentStatusStore.getState().switchProject("project-1");
    useAgentStatusStore.getState().upsertRun(chatRun());
    render(<ChatMcpAttentionAction issueId={TASK} />);
    const banner = screen.getByRole("status");
    expect(banner.textContent).toContain(
      "Agent has not reached Ticketry. It cannot move this ticket.",
    );
    expect(screen.getByRole("button", { name: "End chat: this ticket's chat run" }))
      .toBeTruthy();
  });

  it("shows nothing without the reason, or once the run ended", () => {
    useAgentStatusStore.getState().switchProject("project-1");
    useAgentStatusStore.getState().upsertRun(chatRun({ attention_reason: null }));
    const { container, rerender } = render(<ChatMcpAttentionAction issueId={TASK} />);
    expect(container.textContent).toBe("");
    useAgentStatusStore.getState().upsertRun(chatRun({ state: "exited" }));
    rerender(<ChatMcpAttentionAction issueId={TASK} />);
    expect(container.textContent).toBe("");
  });
});
