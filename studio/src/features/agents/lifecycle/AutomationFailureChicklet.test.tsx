import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";

import { resetStudioApolloClient } from "../../../shared/apollo/client";
import type { AutomationAttemptRecord } from "../status";
import { useAgentStatusStore } from "../status/testStore";
import { AutomationFailureChicklet } from "./AutomationFailureChicklet";

const TASK = "task-1";

function failed(code: string, detail: string, retryable: boolean): AutomationAttemptRecord {
  return {
    attempt_id: `attempt-${code}`,
    root_attempt_id: `attempt-${code}`,
    retry_of_attempt_id: null,
    work_item_id: TASK,
    status: "failed",
    error: `${code}: ${detail}`,
    failure: { code, detail } as AutomationAttemptRecord["failure"],
    retryable,
    delivery_mode: null,
    agent_run_id: null,
    updated_at: "2026-12-08T10:00:00Z",
  };
}

function show(attempt: AutomationAttemptRecord) {
  useAgentStatusStore.getState().switchProject("project-1");
  useAgentStatusStore.getState().upsertAutomationAttempt(attempt);
  return render(<AutomationFailureChicklet issueId={TASK} />);
}

describe("launch-failure chicklet on a chat refusal", () => {
  afterEach(async () => resetStudioApolloClient());

  it("offers Retry and Run in terminal while the chat host is down", () => {
    show(failed("chat_host_unavailable", "chat host is not accepting", true));
    expect(screen.getByTestId("automation-failure-chicklet").title).toBe("Chat host is not running.");
    expect(screen.getByRole("button", { name: "Retry failed automated launch" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Run in terminal" })).toBeTruthy();
  });

  it("offers Run in terminal, not 'Fix required', for material Chat cannot run", () => {
    show(failed("chat_profile_unsupported", "profile fast", false));
    expect(screen.getByTestId("automation-failure-chicklet").title)
      .toBe("This stage uses a Codex profile, which Chat cannot run.");
    expect(screen.queryByText("Fix required")).toBeNull();
    expect(screen.getByRole("button", { name: "Run in terminal" })).toBeTruthy();
  });

  it("offers only ending a live chat run no chat host can stop, and asks first", () => {
    show(failed("chat_host_unavailable", "run-9: live, no chat host installed", true));
    expect(screen.getByTestId("automation-failure-chicklet").title).toBe(
      "The previous chat agent is still live and no chat host is running to stop it. End it, then try again.",
    );
    expect(screen.queryByRole("button", { name: "Retry failed automated launch" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Run in terminal" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "End previous chat run" }));
    expect(screen.getByRole("button", { name: "End chat" })).toBe(document.activeElement);
    fireEvent.click(screen.getByRole("button", { name: "Keep" }));
    expect(screen.getByRole("button", { name: "End previous chat run" })).toBeTruthy();
  });
});
