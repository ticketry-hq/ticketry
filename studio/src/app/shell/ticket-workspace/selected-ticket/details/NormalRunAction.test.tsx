import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunHostOverride } from "../../../../../features/agents/run-host";
import type { WorkItem } from "../../../../../shared/api/types";

const launchDefaultAgent = vi.fn();
let override: RunHostOverride = { offered: true, defaultHost: "t3_thread", chatNote: null };
let chip = "Chat";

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
  RunHostChip: ({ id }: { id: string }) => <span id={id} data-run-host={chip}>{chip}</span>,
}));
vi.mock("../../../../../features/settings", () => ({
  refreshSubtreeRunCapabilities: vi.fn(),
  useLaunchBindingStatesQuery: () => ({ data: {} }),
}));
const runTabWatch = { acknowledge: vi.fn(), cancel: vi.fn() };
vi.mock("../../../../../features/work-items", async () => ({
  // The real notice, over the mocked toast and workspace store below.
  ...(await vi.importActual<
    typeof import("../../../../../features/work-items/runItemOutcomeNotice")
  >("../../../../../features/work-items/runItemOutcomeNotice")),
  registerNormalRunCommand: () => () => undefined,
  runWorkItem: vi.fn(),
  startNormalRun: vi.fn(),
  watchNewTaskRunTab: () => runTabWatch,
}));
vi.mock("../../../../navigation/useGlobalShortcutLabel", () => ({
  useGlobalShortcutLabel: () => null,
}));
const toast = vi.hoisted(() => ({ success: vi.fn(), info: vi.fn(), error: vi.fn() }));
const selectChatRun = vi.hoisted(() => vi.fn());
vi.mock("../../../../../state/clientStore", () => ({
  toast,
  useClientStore: { getState: () => ({ selectChatRun }) },
}));

const { RunItemAction } = await import("./NormalRunAction");

const task = { id: "item-1", project_id: "project-1" } as WorkItem;
const STARTED = { delivery: "started", agentRunId: "run-new" };

beforeEach(() => {
  vi.clearAllMocks();
  launchDefaultAgent.mockReset();
  launchDefaultAgent.mockResolvedValue(STARTED);
  override = { offered: true, defaultHost: "t3_thread", chatNote: null };
  chip = "Chat";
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

  it("reads 'Running…' and holds both parts while the launch is in flight", async () => {
    let finish!: () => void;
    launchDefaultAgent.mockReturnValue(
      new Promise((resolve) => { finish = () => resolve(STARTED); }),
    );
    render(<RunItemAction task={task} moduleId={null} registerShortcut={false} />);
    const main = screen.getByRole("button", { name: "Run item" });
    fireEvent.click(main);
    expect(main.textContent).toContain("Running…");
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
      "item-1",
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

// CDN-3634: a ticket with a running chat takes the press into that chat.
describe("Run item with a running chat", () => {
  async function press() {
    render(<RunItemAction task={task} moduleId="module-1" registerShortcut={false} />);
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Run item" }));
    });
  }

  it("a started run keeps the new-tab watch and says the run started", async () => {
    await press();
    expect(runTabWatch.acknowledge).toHaveBeenCalled();
    expect(selectChatRun).not.toHaveBeenCalled();
    expect(toast.success).toHaveBeenCalledWith("Agent run started.");
  });

  it("a prompt sent into the chat shows that chat's tab and says so", async () => {
    launchDefaultAgent.mockResolvedValue({ delivery: "sent_to_chat", agentRunId: "run-chat" });
    await press();
    expect(runTabWatch.cancel).toHaveBeenCalled();
    expect(runTabWatch.acknowledge).not.toHaveBeenCalled();
    expect(selectChatRun).toHaveBeenCalledWith("item-1", "run-chat");
    expect(toast.success).toHaveBeenCalledWith("Sent this state's prompt to the running chat.");
  });

  it("a prompt the chat already had shows that chat's tab and says nothing was sent", async () => {
    launchDefaultAgent.mockResolvedValue({ delivery: "already_sent", agentRunId: "run-chat" });
    await press();
    expect(selectChatRun).toHaveBeenCalledWith("item-1", "run-chat");
    expect(toast.success).not.toHaveBeenCalled();
    expect(toast.info).toHaveBeenCalledWith(
      "Nothing sent: the running chat already has this state's prompt since the ticket last moved.",
    );
    expect(toastLaunchRefusal).not.toHaveBeenCalled();
  });
});
