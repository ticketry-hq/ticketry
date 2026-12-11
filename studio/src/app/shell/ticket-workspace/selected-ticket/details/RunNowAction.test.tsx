import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunHostOverride } from "../../../../../features/agents/run-host";
import type { WorkItem } from "../../../../../shared/api/types";

const startRunNow = vi.fn();
const shortcuts = new Map<string, () => void>();
// Each folder step is held until the test lets it proceed, like the board Module folder chooser.
let holdFolderStep = false;
const heldSteps: Array<() => void> = [];
const folderLaunch = vi.fn(async (proceed: () => void) => {
  if (holdFolderStep) heldSteps.push(proceed);
  else proceed();
});
let pending = false;
let liveChat = false;
let override: RunHostOverride = { offered: true, defaultHost: "terminal", chatNote: null };

vi.mock("../../../../../features/work-items", () => ({
  isRunNowEligible: () => true,
  registerRunNowCommand: (issueId: string, command: () => void) => {
    shortcuts.set(issueId, command);
    return () => shortcuts.delete(issueId);
  },
  startRunNow: (...args: unknown[]) => startRunNow(...args),
  useRunNowPending: () => pending,
  useRunNowTransitions: () => [],
}));
vi.mock("../../../../../features/board-sharing/useLaunchModuleFolder", () => ({
  useLaunchModuleFolder: () => ({ launch: folderLaunch, pending: false, prompt: null }),
}));
vi.mock("../../../../navigation/useGlobalShortcutLabel", () => ({
  useGlobalShortcutLabel: () => "R",
}));
vi.mock("../../../../../features/agent-chat", () => ({
  useHasLiveTaskChat: () => liveChat,
}));
vi.mock("../../../../../features/agents/run-host", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../../features/agents/run-host")>()),
  useRunHostOverride: () => override,
  useRunHostChip: () => ({ kind: "host", label: override.offered && override.defaultHost === "t3_thread" ? "Chat" : "Terminal" }),
}));

const { RunNowAction } = await import("./RunNowAction");

const item = { id: "item-1", project_id: "project-1", issue_type: "story" } as WorkItem;

function renderRunNow() {
  render(<RunNowAction item={item} moduleId="module-1" states={[]} issueTypes={[]} />);
}

beforeEach(() => {
  startRunNow.mockReset();
  folderLaunch.mockClear();
  holdFolderStep = false;
  heldSteps.length = 0;
  pending = false;
  liveChat = false;
  override = { offered: true, defaultHost: "terminal", chatNote: null };
});

describe("Run now host override", () => {
  it("keeps Run now distinct from Run item when it adds a chat", () => {
    liveChat = true;
    override = { offered: true, defaultHost: "t3_thread", chatNote: null };
    renderRunNow();
    fireEvent.click(screen.getByRole("button", { name: "Run now · add chat" }));
    expect(startRunNow).toHaveBeenCalledWith(item, "module-1");
    expect(screen.queryByRole("button", { name: "Add chat" })).toBeNull();
  });
  it("sends no host from the main part, so Rust resolves the default", () => {
    renderRunNow();
    fireEvent.click(screen.getByRole("button", { name: "Run now" }));
    expect(startRunNow).toHaveBeenCalledWith(item, "module-1");
  });

  it("passes the host chosen in the menu", () => {
    renderRunNow();
    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Run in chat" }));
    expect(startRunNow).toHaveBeenCalledWith(item, "module-1", "t3_thread");
  });

  it("carries the selected environment into Run now", () => {
    const primary = { key: "built-in", label: "Built into Ticketry", environmentId: "built-in", isDefault: true, unavailable: null };
    const alternate = { key: "attached", label: "My T3 Code", environmentId: "attached", isDefault: false, unavailable: null };
    override = {
      offered: true, defaultHost: "t3_thread", chatNote: null,
      chatDevices: { defaultDevice: primary, options: [primary, alternate] },
    };
    renderRunNow();
    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Run in chat · My T3 Code" }));
    expect(startRunNow).toHaveBeenCalledWith(item, "module-1", "t3_thread", "attached");
  });

  it("offers no caret when the chat host is off or in the browser", () => {
    override = { offered: false };
    renderRunNow();
    expect(screen.getByRole("button", { name: "Run now" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Choose where to run" })).toBeNull();
  });

  it("reads 'Running now…', named so, and holds the caret while pending", () => {
    pending = true;
    renderRunNow();
    const main = screen.getByRole("button", { name: "Running now…" });
    expect(main.textContent).toBe("Running now…");
    expect(main.getAttribute("aria-busy")).toBe("true");
    expect(
      screen.getByRole("button", { name: "Choose where to run" }).getAttribute("aria-disabled"),
    ).toBe("true");
  });
});

describe("Run now shortcut", () => {
  it("takes the button's Module folder step before starting", () => {
    holdFolderStep = true;
    const { unmount } = render(<RunNowAction item={item} moduleId="module-1" states={[]} issueTypes={[]} />);
    shortcuts.get(item.id)!();
    expect(folderLaunch).toHaveBeenCalledOnce();
    expect(startRunNow).not.toHaveBeenCalled();
    heldSteps[0]!();
    expect(startRunNow).toHaveBeenCalledWith(item, "module-1");

    fireEvent.click(screen.getByRole("button", { name: "Run now" }));
    expect(folderLaunch).toHaveBeenCalledTimes(2);
    heldSteps[1]!();
    expect(startRunNow.mock.calls).toEqual([[item, "module-1"], [item, "module-1"]]);
    unmount();
    expect(shortcuts.has(item.id)).toBe(false);
  });
});
