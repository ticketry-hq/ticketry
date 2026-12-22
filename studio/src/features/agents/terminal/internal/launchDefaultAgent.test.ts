import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  createBrowserRuntime,
  initializeStudioRuntime,
  type BrowserRunItemRuntime,
} from "../../../../runtime";
import { resetStudioApolloClient } from "../../../../shared/apollo/client";
import {
  deferWorktreeTrust,
  isWorktreeTrustDeferred,
} from "../../worktrees/worktreeTrustDeferrals";
import { launchDefaultAgent } from "./launchDefaultAgent";
import { createDefaultInteractiveTaskLaunch } from "./mutationTransport";

const tauri = vi.hoisted(() => ({
  invoke: vi.fn(),
  isTauri: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", () => tauri);
vi.mock("./mutationTransport", () => ({
  createDefaultInteractiveTaskLaunch: vi.fn(),
}));

const TASK = "task-with-deferred-trust";
const PATH = "/checkouts/task-with-deferred-trust";

describe("default agent launch worktree trust", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    deferWorktreeTrust(TASK, PATH);
  });

  afterEach(async () => {
    initializeStudioRuntime(createBrowserRuntime({ environment: {} }));
    await resetStudioApolloClient();
  });

  it("resumes trust requests when a desktop execution starts", async () => {
    tauri.isTauri.mockReturnValue(true);
    tauri.invoke.mockResolvedValue({ agent_run_id: "run-1" });

    await launchDefaultAgent(TASK);

    expect(isWorktreeTrustDeferred(TASK, PATH)).toBe(false);
    expect(tauri.invoke).toHaveBeenCalledWith(
      "desktop_launch_default_coding_agent",
      { issueId: TASK },
    );
  });

  it("resumes trust requests when a browser execution starts", async () => {
    tauri.isTauri.mockReturnValue(false);
    vi.mocked(createDefaultInteractiveTaskLaunch).mockResolvedValue({
      agent_run_id: "run-1",
    });

    await launchDefaultAgent(TASK, {
      projectId: "project-1",
      moduleId: "module-1",
    });

    expect(isWorktreeTrustDeferred(TASK, PATH)).toBe(false);
  });

  it("sends a person's host choice and nothing when Rust resolves the default", async () => {
    tauri.isTauri.mockReturnValue(true);
    tauri.invoke.mockResolvedValue({ agent_run_id: "run-1" });

    await launchDefaultAgent(TASK, undefined, "terminal");

    expect(tauri.invoke).toHaveBeenCalledWith(
      "desktop_launch_default_coding_agent",
      { issueId: TASK, host: "terminal" },
    );
  });

  describe("in the browser", () => {
    function adapter(chatHost: boolean): BrowserRunItemRuntime {
      const runItem: BrowserRunItemRuntime = {
        chatHostInstalled: vi.fn(async () => chatHost),
        launch: vi.fn(async () => ({ agent_run_id: "run-1" })),
      };
      initializeStudioRuntime({
        ...createBrowserRuntime({ environment: {} }),
        browserRunItem: runItem,
      });
      tauri.isTauri.mockReturnValue(false);
      return runItem;
    }

    const context = { projectId: "project-1", moduleId: "module-1" };

    // TICKETRY_ADAPTER_CHAT_HOST=1: Run item takes the Rust path Run now,
    // auto-start and graph runs take, so Rust resolves the host (D-9).
    it("runs where Rust resolves when the adapter has a chat host", async () => {
      const runItem = adapter(true);

      await launchDefaultAgent(TASK, context);
      await launchDefaultAgent(TASK, undefined, "terminal");

      expect(runItem.launch).toHaveBeenNthCalledWith(1, TASK, undefined);
      expect(runItem.launch).toHaveBeenNthCalledWith(2, TASK, "terminal");
      expect(createDefaultInteractiveTaskLaunch).not.toHaveBeenCalled();
    });

    it("keeps the terminal launch when the adapter has no chat host", async () => {
      const runItem = adapter(false);
      vi.mocked(createDefaultInteractiveTaskLaunch).mockResolvedValue({
        agent_run_id: "run-1",
      });

      await launchDefaultAgent(TASK, context);

      expect(runItem.launch).not.toHaveBeenCalled();
      expect(createDefaultInteractiveTaskLaunch).toHaveBeenCalledWith({
        projectId: "project-1",
        issueId: TASK,
        moduleId: "module-1",
      });
    });
  });

  // CDN-3634: the press reports whether it reached the ticket's running chat.
  it("reports what the press did, and a start when no chat run is named", async () => {
    tauri.isTauri.mockReturnValue(true);
    tauri.invoke
      .mockResolvedValueOnce({ agent_run_id: "run-chat", delivery: "sent_to_chat" })
      .mockResolvedValueOnce({ agent_run_id: "run-chat", delivery: "already_sent" })
      .mockResolvedValueOnce({ agent_run_id: "run-2" })
      .mockResolvedValueOnce({ delivery: "already_sent" });

    await expect(launchDefaultAgent(TASK)).resolves.toEqual({
      delivery: "sent_to_chat",
      agentRunId: "run-chat",
    });
    await expect(launchDefaultAgent(TASK)).resolves.toEqual({
      delivery: "already_sent",
      agentRunId: "run-chat",
    });
    await expect(launchDefaultAgent(TASK)).resolves.toEqual({
      delivery: "started",
      agentRunId: "run-2",
    });
    await expect(launchDefaultAgent(TASK)).resolves.toEqual({
      delivery: "started",
      agentRunId: null,
    });
  });
});
