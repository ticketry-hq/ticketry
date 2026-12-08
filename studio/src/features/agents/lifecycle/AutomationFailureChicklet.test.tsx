import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { resetStudioApolloClient } from "../../../shared/apollo/client";
import type { AutomationAttemptRecord } from "../status";
import { useAgentStatusStore } from "../status/testStore";
import { AutomationFailureChicklet } from "./AutomationFailureChicklet";
import { FAILED_LAUNCH_ALREADY_RETRIED } from "./ChatRefusalChickletActions";
import { useToastStore } from "../../../app/shell/toastStore";

const TASK = "task-1";

const writers = vi.hoisted(() => ({
  launchDefaultAgent: vi.fn(),
  retryAutomationAttempt: vi.fn(),
  dismissAutomationAttempt: vi.fn(),
}));
vi.mock("../terminal", async (original) => ({
  ...(await original<typeof import("../terminal")>()),
  launchDefaultAgent: writers.launchDefaultAgent,
}));
vi.mock("../status/retryAutomationAttempt", () => ({
  retryAutomationAttempt: writers.retryAutomationAttempt,
}));
vi.mock("../status/dismissAutomationAttempt", () => ({
  dismissAutomationAttempt: writers.dismissAutomationAttempt,
}));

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

function show(...attempts: AutomationAttemptRecord[]) {
  useAgentStatusStore.getState().switchProject("project-1");
  for (const attempt of attempts) useAgentStatusStore.getState().upsertAutomationAttempt(attempt);
  return render(<AutomationFailureChicklet issueId={TASK} />);
}

describe("launch-failure chicklet on a chat refusal", () => {
  afterEach(async () => {
    vi.clearAllMocks();
    await resetStudioApolloClient();
  });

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

  it("Run in terminal settles the failed attempt, so no later Retry replaces the terminal agent", async () => {
    writers.launchDefaultAgent.mockResolvedValue(undefined);
    writers.dismissAutomationAttempt.mockResolvedValue(undefined);
    const attempt = failed("chat_host_unavailable", "chat host is not accepting", true);
    show(attempt);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Run in terminal" }));
    });
    expect(writers.launchDefaultAgent).toHaveBeenCalledWith(TASK, undefined, "terminal");
    await waitFor(() =>
      expect(writers.dismissAutomationAttempt).toHaveBeenCalledWith(attempt.attempt_id));
  });

  it("keeps the failed attempt when the terminal launch is refused", async () => {
    writers.launchDefaultAgent.mockRejectedValue("terminal_launch_unavailable");
    show(failed("chat_host_unavailable", "chat host is not accepting", true));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Run in terminal" }));
    });
    expect(writers.dismissAutomationAttempt).not.toHaveBeenCalled();
  });

  it("never offers Retry for a folder Chat cannot run in, and names it plainly", () => {
    show(failed("chat_folder_not_a_checkout", "folder /x", true));
    expect(screen.getByTestId("automation-failure-chicklet").title)
      .toBe("Chat runs need a git checkout for this ticket.");
    expect(screen.queryByRole("button", { name: "Retry failed automated launch" })).toBeNull();
    expect(screen.getByRole("button", { name: "Run in terminal" })).toBeTruthy();
  });

  it("retries only the attempts whose own refusal allows Retry", async () => {
    writers.retryAutomationAttempt.mockResolvedValue(undefined);
    const material = {
      ...failed("chat_profile_unsupported", "profile fast", true),
      updated_at: "2026-12-08T09:00:00Z",
    };
    const host = failed("chat_host_unavailable", "chat host is not accepting", true);
    show(material, host);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Retry failed automated launch" }));
    });
    expect(writers.retryAutomationAttempt).toHaveBeenCalledTimes(1);
    expect(writers.retryAutomationAttempt).toHaveBeenCalledWith(host.attempt_id);
  });

  it("names an unusable module folder instead of showing its code", () => {
    show(failed("module_folder_unusable", "folder missing", true));
    expect(screen.getByTestId("automation-failure-chicklet").title)
      .not.toContain("module_folder_unusable");
  });

  it("holds Retry while its Run in terminal launch is in flight", async () => {
    let finish!: () => void;
    writers.launchDefaultAgent.mockReturnValue(new Promise<void>((resolve) => { finish = resolve; }));
    writers.dismissAutomationAttempt.mockResolvedValue(true);
    show(failed("chat_host_unavailable", "chat host is not accepting", true));
    const retry = screen.getByRole("button", { name: "Retry failed automated launch" });
    fireEvent.click(screen.getByRole("button", { name: "Run in terminal" }));

    expect(retry).toBeDisabled();
    fireEvent.click(retry);
    expect(writers.retryAutomationAttempt).not.toHaveBeenCalled();
    await act(async () => finish());
  });

  it("holds Run in terminal while its Retry is in flight", async () => {
    let finish!: () => void;
    writers.retryAutomationAttempt.mockReturnValue(new Promise<void>((resolve) => { finish = resolve; }));
    show(failed("chat_host_unavailable", "chat host is not accepting", true));
    fireEvent.click(screen.getByRole("button", { name: "Retry failed automated launch" }));

    const terminal = screen.getByRole("button", { name: "Run in terminal" });
    expect(terminal).toBeDisabled();
    fireEvent.click(terminal);
    expect(writers.launchDefaultAgent).not.toHaveBeenCalled();
    await act(async () => finish());
  });

  it("says so when the failed launch was retried meanwhile and so was not cleared", async () => {
    writers.launchDefaultAgent.mockResolvedValue(undefined);
    writers.dismissAutomationAttempt.mockResolvedValue(false);
    show(failed("chat_host_unavailable", "chat host is not accepting", true));
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Run in terminal" }));
    });
    await waitFor(() => expect(useToastStore.getState().toasts.map((toast) => toast.message))
      .toContain(FAILED_LAUNCH_ALREADY_RETRIED));
  });
});
