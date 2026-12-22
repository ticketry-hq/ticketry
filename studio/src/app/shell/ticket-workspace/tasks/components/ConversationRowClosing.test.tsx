import { fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useClosingChats } from "../../../../../features/agent-chat/closingChats";
import { scratchBucketId, useTerminalStore } from "../../../../../features/agents/terminal";
import { TEMP_TASK_ID } from "../../../../../features/agents/types";
import { useClientStore } from "../../../../../state/clientStore";
import { moveTaskSelection, type NavigationContext } from "../../../../navigation/navigationContext";
import type { InstantRunRow, TreeRow } from "../TasksPane";
import { instantRunPlanningRowId } from "../internal/instantRunTicketNavigation";
import { InstantRunPlanningRow } from "./ConversationRows";

vi.mock("../../../../../features/agents/terminal", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../../features/agents/terminal")>()),
  instantRunTicketFor: () => ({ host: "t3_thread", outsideActivityAt: null }),
}));

function chatRow(runId: string, name: string): InstantRunRow {
  return {
    kind: "instant-run",
    runId,
    moduleId: "module-1",
    name,
    startedAt: "2026-12-10T09:00:00Z",
    hosted: true,
    ended: false,
  } as InstantRunRow;
}

describe("a Conversations chat whose close is in flight", () => {
  beforeEach(() => {
    useClosingChats.setState({ closing: { "chat-1": true } });
    useTerminalStore.setState({ sessions: {}, sessionByRun: {} });
    useClientStore.setState({
      selectedModuleId: "module-1",
      selectedTaskId: TEMP_TASK_ID,
      workspaces: {},
      activeByTask: {},
    });
  });

  afterEach(() => useClosingChats.setState({ closing: {} }));

  it("reads Closing…, is announced busy and dimmed, and ignores a click", () => {
    const onClick = vi.fn();
    render(<InstantRunPlanningRow row={chatRow("chat-1", "Resize flicker")} isSelected={false} onClick={onClick} />);
    const row = screen.getByRole("treeitem");
    expect(row).toHaveAttribute("aria-busy", "true");
    expect(row).toHaveAttribute("aria-disabled", "true");
    expect(row.className).toContain("opacity-50");
    expect(row.className).not.toContain("hover:bg-pane-title");
    expect(row).toHaveTextContent("Closing…");
    fireEvent.click(row);
    expect(onClick).not.toHaveBeenCalled();
  });

  it("shows its ordinary row again once the close is answered", () => {
    const onClick = vi.fn();
    const view = render(<InstantRunPlanningRow row={chatRow("chat-1", "Resize flicker")} isSelected={false} onClick={onClick} />);
    useClosingChats.setState({ closing: {} });
    view.rerender(<InstantRunPlanningRow row={chatRow("chat-1", "Resize flicker")} isSelected={false} onClick={onClick} />);
    const row = screen.getByRole("treeitem");
    expect(row).not.toHaveAttribute("aria-busy");
    expect(row).not.toHaveTextContent("Closing…");
    fireEvent.click(row);
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("is stepped past by Down and Up in the tree", () => {
    const rows = [
      { kind: "scratch", moduleId: "module-1" },
      chatRow("chat-1", "Closing chat"),
      chatRow("chat-2", "Next chat"),
    ] as unknown as TreeRow[];
    const context = (selected: string) => ({
      event: new KeyboardEvent("keydown", { key: "ArrowDown" }),
      taskRows: rows,
      tasks: { selectedPlanningRowId: selected },
    }) as unknown as NavigationContext;
    moveTaskSelection(context(TEMP_TASK_ID), 1);
    const bucket = scratchBucketId("module-1");
    expect(useClientStore.getState().workspaces[bucket]?.activeChatRunId).toBe("chat-2");
    moveTaskSelection(context(instantRunPlanningRowId("chat-2")), -1);
    expect(useClientStore.getState().workspaces[bucket]?.active).toBe("details");
    expect(useClientStore.getState().selectedTaskId).toBe(TEMP_TASK_ID);
  });
});
