import { afterEach, describe, expect, it, vi } from "vitest";

import { useToastStore } from "../../app/shell/toastStore";
import type { WorkItem } from "../../shared/api/types";
import { RunNowRefusalError, type RunNowRefusal } from "./internal/runNowTransport";
import { toastRunNowLaunchRefusal } from "./runNowChatRefusal";

const launch = vi.hoisted(() => ({ launchDefaultAgent: vi.fn() }));
vi.mock("../agents/terminal", async (original) => ({
  ...(await original<typeof import("../agents/terminal")>()),
  launchDefaultAgent: launch.launchDefaultAgent,
}));

const ITEM = { id: "story-1", project_id: "project-1" } as WorkItem;

function refused(overrides: Partial<RunNowRefusal>): RunNowRefusalError {
  return new RunNowRefusalError({
    target_id: ITEM.id,
    committed_state: null,
    committed_issue_type: null,
    run: null,
    detail: "refused",
    code: "chat_host_unavailable",
    ...overrides,
  });
}

function onlyToast() {
  const toasts = useToastStore.getState().toasts;
  expect(toasts).toHaveLength(1);
  return toasts[0]!;
}

afterEach(() => {
  useToastStore.setState({ toasts: [] });
  vi.clearAllMocks();
});

describe("Run now chat refusals", () => {
  it("refused before moving: Run in terminal sends Run now again on the terminal", () => {
    const again = { retry: vi.fn(), runAgainInTerminal: vi.fn() };
    expect(toastRunNowLaunchRefusal(refused({}), ITEM, "module-1", again)).toBe(true);
    const toast = onlyToast();
    expect(toast).toMatchObject({
      kind: "error",
      message: "Run now could not be started: Chat host is not running.",
    });
    expect(toast.actions?.map((action) => action.label)).toEqual(["Retry", "Run in terminal"]);
    toast.actions![1]!.run();
    expect(again.runAgainInTerminal).toHaveBeenCalledTimes(1);
  });

  it("moved but not started: a warning, and Run in terminal runs the moved item", async () => {
    launch.launchDefaultAgent.mockResolvedValue(undefined);
    const again = { retry: vi.fn(), runAgainInTerminal: vi.fn() };
    const error = refused({
      code: "chat_provider_unsupported",
      committed_state: { id: "implement", name: "Implement" },
    });
    expect(toastRunNowLaunchRefusal(error, ITEM, "module-1", again)).toBe(true);
    const toast = onlyToast();
    expect(toast).toMatchObject({
      kind: "warning",
      message: "Moved to Implement, but the agent did not start: "
        + "Chat runs only Claude and Codex agents; this stage uses another provider.",
    });
    expect(toast.actions?.map((action) => action.label)).toEqual(["Run in terminal"]);
    toast.actions![0]!.run();
    await vi.waitFor(() => expect(launch.launchDefaultAgent).toHaveBeenCalledWith(
      ITEM.id,
      { projectId: "project-1", moduleId: "module-1" },
      "terminal",
    ));
    expect(again.runAgainInTerminal).not.toHaveBeenCalled();
  });

  it("moved but not started after a Chat choice: Retry keeps the chosen host", async () => {
    launch.launchDefaultAgent.mockResolvedValue(undefined);
    const again = { host: "t3_thread" as const, retry: vi.fn(), runAgainInTerminal: vi.fn() };
    const error = refused({ committed_state: { id: "implement", name: "Implement" } });
    expect(toastRunNowLaunchRefusal(error, ITEM, "module-1", again)).toBe(true);
    const toast = onlyToast();
    expect(toast.actions?.map((action) => action.label)).toEqual(["Retry", "Run in terminal"]);
    toast.actions![0]!.run();
    await vi.waitFor(() => expect(launch.launchDefaultAgent).toHaveBeenCalledWith(
      ITEM.id,
      { projectId: "project-1", moduleId: "module-1" },
      "t3_thread",
    ));
    expect(again.retry).not.toHaveBeenCalled();
  });

  it("leaves every other refusal to the Run now toast", () => {
    const again = { retry: vi.fn(), runAgainInTerminal: vi.fn() };
    expect(toastRunNowLaunchRefusal(refused({ code: "binding_not_configured" }), ITEM, null, again))
      .toBe(false);
    expect(toastRunNowLaunchRefusal(new Error("x"), ITEM, null, again)).toBe(false);
    expect(useToastStore.getState().toasts).toEqual([]);
  });
});
