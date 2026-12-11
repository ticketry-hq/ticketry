import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunHostOverride } from "../../../../../features/agents/run-host";
import type { WorkItem } from "../../../../../shared/api/types";

const launchDefaultAgent = vi.fn();
let override: RunHostOverride = { offered: true, defaultHost: "t3_thread", chatNote: null };
let chip = "Chat";
let existingChat = false;

vi.mock("../../../../../features/agent-chat", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../../features/agent-chat")>()),
  useHasLiveTaskChat: () => existingChat,
}));
vi.mock("../../../../../features/agents/terminal", () => ({
  launchDefaultAgent: (...args: unknown[]) => launchDefaultAgent(...args),
  LifecycleBadge: () => null,
}));
const toastLaunchRefusal = vi.fn();
vi.mock("../../../../../features/agents/launch-refusal", () => ({
  toastLaunchRefusal: (...args: unknown[]) => toastLaunchRefusal(...args),
}));
vi.mock("../../../../../features/agents/run-host", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../../features/agents/run-host")>()),
  useRunHostOverride: () => override,
  useRunHostChip: () => ({ kind: "host", label: chip }),
  RunHostChip: ({ id }: { id: string }) => <span id={id} data-run-host={chip}>{chip}</span>,
}));
vi.mock("../../../../../features/settings", () => ({
  refreshSubtreeRunCapabilities: vi.fn(),
  useLaunchBindingStatesQuery: () => ({ data: {} }),
}));
vi.mock("../../../../../features/work-items", () => ({
  registerNormalRunCommand: () => () => undefined,
  runWorkItem: vi.fn(),
  startNormalRun: vi.fn(),
  watchNewTaskRunTab: () => null,
}));
vi.mock("../../../../navigation/useGlobalShortcutLabel", () => ({
  useGlobalShortcutLabel: () => null,
}));
vi.mock("../../../../../state/clientStore", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

const { RunItemAction } = await import("./NormalRunAction");

const task = { id: "item-1", project_id: "project-1" } as WorkItem;

beforeEach(() => {
  launchDefaultAgent.mockReset();
  launchDefaultAgent.mockResolvedValue(undefined);
  override = { offered: true, defaultHost: "t3_thread", chatNote: null };
  chip = "Chat";
  existingChat = false;
});

describe("Run item host override", () => {
  it("shows the default host chip as the button's description and launches with no host", async () => {
    render(<RunItemAction task={task} moduleId={null} registerShortcut={false} />);
    const main = screen.getByRole("button", { name: "Run item" });
    expect(document.getElementById(main.getAttribute("aria-describedby")!)?.textContent).toBe("Chat");
    await act(async () => void fireEvent.click(main));
    expect(launchDefaultAgent).toHaveBeenCalledWith("item-1", undefined, undefined);
  });

  it("launches with the host chosen in the menu, the default marked", async () => {
    render(<RunItemAction task={task} moduleId={null} registerShortcut={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    expect(screen.getByRole("menuitem", { name: "Run in chat (default)" })).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("menuitem", { name: "Run in terminal" }));
    });
    expect(launchDefaultAgent).toHaveBeenCalledWith("item-1", undefined, "terminal");
  });

  it("carries the selected environment into Run item and its retry", async () => {
    const primary = { key: "built-in", label: "Built into Ticketry", environmentId: "built-in", isDefault: true, unavailable: null };
    const alternate = { key: "attached", label: "My T3 Code", environmentId: "attached", isDefault: false, unavailable: null };
    override = {
      offered: true, defaultHost: "t3_thread", chatNote: null,
      chatDevices: { defaultDevice: primary, options: [primary, alternate] },
    };
    launchDefaultAgent.mockRejectedValueOnce("chat_host_unavailable");
    render(<RunItemAction task={task} moduleId={null} registerShortcut={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    await act(async () => void fireEvent.click(screen.getByRole("menuitem", { name: "Run in chat · My T3 Code" })));
    expect(launchDefaultAgent).toHaveBeenLastCalledWith("item-1", undefined, "t3_thread", "attached");
    const handlers = toastLaunchRefusal.mock.lastCall?.[2];
    await act(async () => handlers.retry());
    expect(launchDefaultAgent).toHaveBeenCalledTimes(2);
    expect(launchDefaultAgent).toHaveBeenLastCalledWith("item-1", undefined, "t3_thread", "attached");
  });

  it("uses Add chat for both the chat default and the explicit chat choice", async () => {
    existingChat = true;
    render(<RunItemAction task={task} moduleId={null} registerShortcut={false} />);
    expect(screen.getByRole("button", { name: "Add chat" })).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    expect(screen.getByRole("menuitem", { name: "Run in terminal" })).toBeVisible();
    await act(async () => {
      fireEvent.click(screen.getByRole("menuitem", { name: "Add chat (default)" }));
    });
    expect(launchDefaultAgent).toHaveBeenCalledWith("item-1", undefined, "t3_thread");
  });

  it("reads 'Starting…' and holds both parts while the launch is in flight", async () => {
    let finish!: () => void;
    launchDefaultAgent.mockReturnValue(new Promise<void>((resolve) => { finish = resolve; }));
    render(<RunItemAction task={task} moduleId={null} registerShortcut={false} />);
    const main = screen.getByRole("button", { name: "Run item" });
    fireEvent.click(main);
    expect(main.textContent).toContain("Starting…");
    expect(main.getAttribute("aria-disabled")).toBe("true");
    expect(
      screen.getByRole("button", { name: "Choose where to run" }).getAttribute("aria-disabled"),
    ).toBe("true");
    await act(async () => finish());
    expect(main.textContent).toContain("Run");
    expect(main.hasAttribute("aria-disabled")).toBe(false);
  });

  it("tells the refusal toast which host the refused launch was sent with", async () => {
    launchDefaultAgent.mockRejectedValue("terminal_runtime_start_failed");
    render(<RunItemAction task={task} moduleId={null} registerShortcut={false} />);
    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    await act(async () => {
      fireEvent.click(screen.getByRole("menuitem", { name: "Run in chat (default)" }));
    });
    expect(toastLaunchRefusal).toHaveBeenCalledWith(
      "Agent run could not be started",
      "terminal_runtime_start_failed",
      expect.anything(),
      { host: "t3_thread" },
    );
  });

  it("in the browser keeps a Terminal chip and no caret", () => {
    override = { offered: false };
    chip = "Terminal";
    render(<RunItemAction task={task} moduleId={null} registerShortcut={false} />);
    expect(screen.getByRole("button", { name: "Run item" }).textContent).toContain("Terminal");
    expect(screen.queryByRole("button", { name: "Choose where to run" })).toBeNull();
  });
});
