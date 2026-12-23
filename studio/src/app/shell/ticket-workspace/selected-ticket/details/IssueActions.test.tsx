import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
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
let eligible = true;

vi.mock("../../../../../features/work-items", () => ({
  isRunNowEligible: () => eligible,
  registerRunNowCommand: (issueId: string, command: () => void) => {
    shortcuts.set(issueId, command);
    return () => shortcuts.delete(issueId);
  },
  startRunNow: (...args: unknown[]) => startRunNow(...args),
  useRunNowPending: () => pending,
  useRunNowTransitions: () => [],
}));
vi.mock("../../../../../features/agents/terminal", () => ({
  createWorkItemShell: vi.fn(),
  launchFailureMessage: String,
}));
vi.mock("../../../../../features/board-sharing/useLaunchModuleFolder", () => ({
  useLaunchModuleFolder: () => ({ launch: folderLaunch, pending: false, prompt: null }),
}));
vi.mock("../../../../navigation/useGlobalShortcutLabel", () => ({
  useGlobalShortcutLabel: () => "R",
}));

const { IssueActions } = await import("./IssueActions");

const item = { id: "item-1", project_id: "project-1", issue_type: "story", sub_issues_count: 0 } as WorkItem;

const view = () => (
  <IssueActions task={item} epicId="module-1" moduleId="module-1" states={[]} issueTypes={[]} onDelete={vi.fn()} />
);
const openMenu = () => fireEvent.click(screen.getByRole("button", { name: "Issue actions" }));

beforeEach(() => {
  startRunNow.mockReset();
  folderLaunch.mockClear();
  holdFolderStep = false;
  heldSteps.length = 0;
  pending = false;
  eligible = true;
});

describe("Run now in the ticket's actions menu", () => {
  it("starts the ticket without a host, so Rust resolves the default, and closes the menu", () => {
    render(view());
    openMenu();
    const runNow = screen.getByRole("menuitem", { name: /^Run now without planning/ });
    expect(runNow).toHaveTextContent("R");
    fireEvent.click(runNow);
    expect(startRunNow.mock.calls).toEqual([[item, "module-1"]]);
    expect(screen.queryByRole("menu")).toBeNull();
  });

  it("says it is running beside the closed menu, and holds the item", () => {
    pending = true;
    render(view());
    expect(screen.getByText("Running now…")).toHaveAttribute("aria-live", "polite");
    openMenu();
    expect(screen.getByRole("menuitem", { name: "Running now…" })).toBeDisabled();
  });

  it("leaves out Run now and its shortcut where the ticket cannot skip planning", () => {
    eligible = false;
    render(view());
    openMenu();
    expect(screen.queryByRole("menuitem", { name: /Run now/ })).toBeNull();
    expect(screen.getByRole("menuitem", { name: "Open terminal" })).toBeVisible();
    expect(shortcuts.has(item.id)).toBe(false);
  });

  it("takes the Module folder step first, from the shortcut and the menu alike", () => {
    holdFolderStep = true;
    const { unmount } = render(view());
    act(() => shortcuts.get(item.id)!());
    expect(folderLaunch).toHaveBeenCalledOnce();
    expect(startRunNow).not.toHaveBeenCalled();
    heldSteps[0]!();
    expect(startRunNow).toHaveBeenCalledWith(item, "module-1");

    openMenu();
    fireEvent.click(screen.getByRole("menuitem", { name: /^Run now/ }));
    expect(folderLaunch).toHaveBeenCalledTimes(2);
    heldSteps[1]!();
    expect(startRunNow.mock.calls).toEqual([[item, "module-1"], [item, "module-1"]]);
    unmount();
    expect(shortcuts.has(item.id)).toBe(false);
  });
});
