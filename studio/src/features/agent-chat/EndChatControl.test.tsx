import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { EndChatControl } from "./EndChatControl";

const fake = vi.hoisted(() => ({
  end: vi.fn(async (_runId: string, _host?: string): Promise<boolean> => true),
}));

vi.mock("../agents/actions/agentRunActions", () => ({ endAgentRun: fake.end }));

function renderInRow(onRowClick = vi.fn()) {
  render(
    <div role="tree">
      <div role="treeitem" aria-selected="true" tabIndex={-1} onClick={onRowClick}>
        Resize flicker
        <EndChatControl runId="chat-run-1" title="Resize flicker" />
      </div>
    </div>,
  );
  return onRowClick;
}

describe("EndChatControl", () => {
  beforeEach(() => {
    fake.end.mockReset();
    fake.end.mockResolvedValue(true);
  });

  it("asks before ending, with the keyboard on End chat, and never selects the row", () => {
    const rowClick = renderInRow();
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    expect(screen.getByRole("group", { name: "End Resize flicker?" })).toHaveTextContent("End this chat?");
    expect(screen.getByRole("button", { name: "End chat" })).toHaveFocus();
    expect(fake.end).not.toHaveBeenCalled();
    expect(rowClick).not.toHaveBeenCalled();
  });

  it("Keep and Escape cancel without ending and return the keyboard to the row", () => {
    renderInRow();
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    fireEvent.click(screen.getByRole("button", { name: "Keep" }));
    expect(screen.getByRole("treeitem")).toHaveFocus();
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    fireEvent.keyDown(screen.getByRole("button", { name: "End chat" }), { key: "Escape" });
    expect(screen.getByRole("button", { name: "End chat: Resize flicker" })).toBeVisible();
    expect(screen.getByRole("treeitem")).toHaveFocus();
    expect(fake.end).not.toHaveBeenCalled();
  });

  it("Ending shows while the end is sent, then the row takes the keyboard back", async () => {
    let finish = () => {};
    fake.end.mockImplementation(() => new Promise<boolean>((resolve) => {
      finish = () => resolve(true);
    }));
    renderInRow();
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    fireEvent.click(screen.getByRole("button", { name: "End chat" }));
    expect(screen.getByRole("status")).toHaveTextContent("Ending…");
    expect(fake.end).toHaveBeenCalledWith("chat-run-1", "t3_thread");
    await act(async () => finish());
    expect(screen.getByRole("treeitem")).toHaveFocus();
  });

  it("a failed end stays on the row with Retry", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    fake.end.mockRejectedValueOnce(new Error("database is locked"));
    renderInRow();
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    fireEvent.click(screen.getByRole("button", { name: "End chat" }));
    const failure = await screen.findByRole("alert");
    expect(failure).toHaveTextContent("Not ended");
    expect(failure).toHaveAttribute("title", "database is locked");
    fireEvent.click(screen.getByRole("button", { name: "Retry ending Resize flicker" }));
    await waitFor(() => expect(fake.end).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });
});
