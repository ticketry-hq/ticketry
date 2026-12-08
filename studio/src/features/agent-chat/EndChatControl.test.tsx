import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { EndChatControl } from "./EndChatControl";
import { useEndChatFailures } from "./endChatFailures";

const fake = vi.hoisted(() => ({
  end: vi.fn(async (_runId: string, _host?: string): Promise<boolean> => true),
}));

vi.mock("../agents/actions/agentRunActions", () => ({ endAgentRun: fake.end }));

/**
 * A mouse click as WebKit (the macOS desktop app) delivers it: a pressed
 * button does not take focus, so unless the press is cancelled, focus leaves
 * for the row or for nothing (relatedTarget null) before the click lands.
 */
function webKitClick(button: HTMLElement, focusGoesTo: Element | null = null): void {
  if (fireEvent.mouseDown(button)) {
    const focused = document.activeElement;
    if (focused instanceof HTMLElement) fireEvent.blur(focused, { relatedTarget: focusGoesTo });
  }
  fireEvent.mouseUp(button);
  if (button.isConnected) fireEvent.click(button);
}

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
    useEndChatFailures.setState({ failures: {} });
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

  it.each([
    ["focus cleared (relatedTarget null)", () => null],
    ["focus moved to the row", () => screen.getByRole("treeitem")],
  ])("a WebKit mouse click on End chat ends the chat: %s", async (_case, focusGoesTo) => {
    const rowClick = renderInRow();
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    expect(screen.getByRole("button", { name: "End chat" })).toHaveFocus();
    webKitClick(screen.getByRole("button", { name: "End chat" }), focusGoesTo());
    await waitFor(() => expect(fake.end).toHaveBeenCalledWith("chat-run-1", "t3_thread"));
    expect(rowClick).not.toHaveBeenCalled();
  });

  it("a WebKit mouse click on Keep cancels and returns the keyboard to the row", () => {
    renderInRow();
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    webKitClick(screen.getByRole("button", { name: "Keep" }), null);
    expect(screen.getByRole("treeitem")).toHaveFocus();
    expect(fake.end).not.toHaveBeenCalled();
  });

  it("Ending… keeps the keyboard; a refusal puts it on Retry", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    let refuse = (_error: Error) => {};
    fake.end.mockImplementationOnce(() => new Promise<boolean>((_resolve, reject) => {
      refuse = reject;
    }));
    renderInRow();
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    fireEvent.keyDown(screen.getByRole("button", { name: "End chat" }), { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "End chat" }));
    const ending = screen.getByRole("button", { name: "Ending…" });
    expect(ending).toHaveFocus();
    expect(ending).toHaveAttribute("aria-disabled", "true");
    fireEvent.click(ending);
    expect(fake.end).toHaveBeenCalledTimes(1);
    await act(async () => refuse(new Error("database is locked")));
    expect(screen.getByRole("alert")).toHaveTextContent("Not ended");
    expect(screen.getByRole("button", { name: "Retry ending Resize flicker" })).toHaveFocus();
  });

  it("a refused end outlives the control: shown again, unfocused, after the row is left and revisited", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    fake.end.mockRejectedValueOnce(new Error("database is locked"));
    const view = render(<EndChatControl runId="chat-run-1" title="Resize flicker" />);
    fireEvent.click(screen.getByRole("button", { name: "End chat: Resize flicker" }));
    fireEvent.click(screen.getByRole("button", { name: "End chat" }));
    await screen.findByRole("alert");
    view.unmount();
    const outside = document.createElement("button");
    document.body.append(outside);
    outside.focus();
    render(<EndChatControl runId="chat-run-1" title="Resize flicker" />);
    expect(screen.getByRole("alert")).toHaveTextContent("Not ended");
    expect(screen.getByRole("alert")).toHaveAttribute("title", "database is locked");
    expect(outside).toHaveFocus();
    fireEvent.click(screen.getByRole("button", { name: "Retry ending Resize flicker" }));
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(useEndChatFailures.getState().failures).toEqual({});
    outside.remove();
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
