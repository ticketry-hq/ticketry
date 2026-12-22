import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { DormantWorkspaceTabs } from "../features/task-workspace/internal/DormantWorkspaceTabs";

describe("overhaul acceptance - dormant workspace tabs", () => {
  it("[overhaul-274] folds dormant chips into one bounded dropdown at the tab strip end", () => {
    const closedDocuments = Array.from({ length: 18 }, (_, index) => ({
      id: `document-${index + 1}`,
      rel_path: `spec/document-${index + 1}.md`,
      label: `Document ${index + 1}`,
    }));

    render(
      <DormantWorkspaceTabs
        closedDocuments={closedDocuments}
        resumableChips={[]}
        historyChips={[]}
        resumableSessions={[]}
        resumingRunIds={new Set()}
        onReopenDocument={vi.fn()}
        onResumeTerminal={vi.fn()}
      />,
    );

    expect(screen.queryByRole("menu")).not.toBeInTheDocument();
    fireEvent.click(screen.getByTestId("dormant-tabs-trigger"));

    const menu = screen.getByRole("menu", { name: "Dormant tabs" });
    expect(menu).toHaveClass("max-h-[60vh]", "overflow-y-auto");
    expect(screen.getAllByRole("menuitem", { name: /^Reopen / })).toHaveLength(18);
    expect(within(menu).queryByText("Reopen chat", { exact: true })).not.toBeInTheDocument();
  });

  it("[overhaul-947] reopens the selected chat once and keeps inline retry and Escape reachable", async () => {
    const closedAt = "2026-12-09T20:00:00Z";
    const chat = { runId: "chat-1", title: "Fix flicker", closedAt, closedBy: "t3" };
    const fail = "T3 Code cannot be reached. The chat stays closed. Try again when it is connected.";
    let refuseReopen: (error: Error) => void = () => {};
    const reopen = vi.fn<(runId: string) => Promise<boolean>>()
      .mockImplementationOnce(() => new Promise((_resolve, reject) => { refuseReopen = reject; }))
      .mockResolvedValueOnce(true);
    const menuProps = {
      closedDocuments: [{ id: "doc", rel_path: "spec.md", label: "Spec" }],
      resumableChips: [],
      historyChips: [],
      resumableSessions: [],
      resumingRunIds: new Set<string>(),
      onReopenDocument: vi.fn(),
      onResumeTerminal: vi.fn(),
      onReopenChat: reopen,
    };
    const { rerender } = render(<DormantWorkspaceTabs {...menuProps} closedChats={[
      chat, { ...chat, runId: "chat-2", title: "Review color", closedBy: "person" },
    ]} />);

    const trigger = screen.getByRole("button", { name: "Dormant tabs (3)" });
    fireEvent.click(trigger);
    const first = screen.getByRole("menuitem", { name: "Reopen chat Fix flicker" });
    const second = screen.getByRole("menuitem", { name: "Reopen chat Review color" });
    expect(first).toHaveFocus();
    expect(first).toHaveTextContent("Settled in T3");
    expect(first.querySelector("time")).toHaveAttribute("datetime", closedAt);
    expect(second).not.toHaveTextContent("Settled in T3");
    fireEvent.keyDown(first, { key: "ArrowDown" });
    expect(second).toHaveFocus();
    fireEvent.keyDown(second, { key: "ArrowUp" });
    expect(first).toHaveFocus();

    // Browser default activation of a focused button produces a click.
    fireEvent.click(first);
    fireEvent.click(first);
    expect(reopen).toHaveBeenCalledTimes(1);
    expect(reopen).toHaveBeenCalledWith("chat-1");
    expect(first).toHaveFocus();
    expect(first).toHaveAttribute("aria-disabled", "true");
    expect(first).toHaveAttribute("aria-busy", "true");
    expect(first).toHaveTextContent("Reopening…");
    expect(screen.getByRole("status")).toHaveTextContent("Reopening Fix flicker");

    await act(async () => { refuseReopen(new Error(fail)); });
    expect(screen.getByRole("alert")).toHaveTextContent(fail);
    expect(first).toHaveFocus();
    expect(first).toHaveTextContent("Fix flicker");
    expect(first).not.toHaveAttribute("aria-disabled");
    fireEvent.keyDown(first, { key: "Escape" });
    expect(trigger).toHaveFocus();
    expect(screen.queryByRole("menu")).not.toBeInTheDocument();

    fireEvent.click(trigger);
    fireEvent.click(screen.getByRole("menuitem", { name: "Reopen chat Fix flicker" }));
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    expect(reopen).toHaveBeenCalledTimes(2);
    rerender(<DormantWorkspaceTabs {...menuProps} closedChats={[]} />);
    expect(screen.getByRole("button", { name: "Dormant tabs (1)" })).toBeInTheDocument();
  });
});
