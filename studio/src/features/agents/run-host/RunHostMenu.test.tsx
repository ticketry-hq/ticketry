import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { RunHostMenu, type RunHostMenuProps } from "./RunHostMenu";
import { CHAT_HOST_DOWN_NOTE, CHAT_HOST_STARTING_NOTE } from "./runHostOverrideModel";

function renderMenu(props: Partial<RunHostMenuProps> = {}) {
  const onChoose = vi.fn();
  const view = render(
    <div>
      <RunHostMenu
        defaultHost="terminal"
        chatNote={null}
        onChoose={onChoose}
        pending={false}
        label="Run item"
        {...props}
      />
      <button type="button">Outside</button>
    </div>,
  );
  const caret = screen.getByRole("button", { name: "Choose where to run" });
  return { onChoose, caret, view };
}

const menu = () => screen.queryByRole("menu", { name: "Run item: where to run" });
const item = (name: RegExp) => screen.getByRole("menuitem", { name });

describe("Run host menu", () => {
  it("is a menu button that opens on a press with focus on the first item, the default marked", () => {
    const { caret } = renderMenu();
    expect(caret.getAttribute("aria-haspopup")).toBe("menu");
    expect(caret.getAttribute("aria-expanded")).toBe("false");

    fireEvent.click(caret);

    expect(caret.getAttribute("aria-expanded")).toBe("true");
    expect(menu()).not.toBeNull();
    expect(document.activeElement).toBe(item(/^Run in terminal \(default\)$/));
    expect(item(/^Run in chat$/)).toBeTruthy();
  });

  it("opens with Alt+Down, moves with arrows, Home and End, and chooses with Enter", () => {
    const { caret, onChoose } = renderMenu({ defaultHost: "t3_thread" });
    fireEvent.keyDown(caret, { key: "ArrowDown", altKey: true });
    const terminal = item(/^Run in terminal$/);
    const chat = item(/^Run in chat \(default\)$/);
    expect(document.activeElement).toBe(terminal);

    fireEvent.keyDown(terminal, { key: "ArrowDown" });
    expect(document.activeElement).toBe(chat);
    fireEvent.keyDown(chat, { key: "ArrowDown" });
    expect(document.activeElement).toBe(terminal);
    fireEvent.keyDown(terminal, { key: "ArrowUp" });
    expect(document.activeElement).toBe(chat);
    fireEvent.keyDown(chat, { key: "Home" });
    expect(document.activeElement).toBe(terminal);
    fireEvent.keyDown(terminal, { key: "End" });
    expect(document.activeElement).toBe(chat);

    fireEvent.keyDown(chat, { key: "Enter" });
    expect(onChoose).toHaveBeenCalledWith("t3_thread");
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(caret);
  });

  it("chooses with Space, and Up on the caret opens on the last item", () => {
    const { caret, onChoose } = renderMenu();
    fireEvent.keyDown(caret, { key: "ArrowUp" });
    expect(document.activeElement).toBe(item(/^Run in chat$/));
    fireEvent.keyDown(document.activeElement!, { key: "Home" });
    fireEvent.keyDown(document.activeElement!, { key: " " });
    expect(onChoose).toHaveBeenCalledWith("terminal");
    expect(document.activeElement).toBe(caret);
  });

  it("chooses with a pointer press", () => {
    const { caret, onChoose } = renderMenu();
    fireEvent.click(caret);
    fireEvent.click(item(/^Run in chat$/));
    expect(onChoose).toHaveBeenCalledWith("t3_thread");
    expect(menu()).toBeNull();
  });

  it("closes on Escape and on Tab with focus back on the caret, launching nothing", () => {
    const { caret, onChoose } = renderMenu();
    for (const key of ["Escape", "Tab"]) {
      fireEvent.click(caret);
      fireEvent.keyDown(document.activeElement!, { key });
      expect(menu()).toBeNull();
      expect(document.activeElement).toBe(caret);
      expect(caret.getAttribute("aria-expanded")).toBe("false");
    }
    expect(onChoose).not.toHaveBeenCalled();
  });

  it("closes on a press outside, and a second caret press closes it", () => {
    const { caret, onChoose } = renderMenu();
    fireEvent.click(caret);
    fireEvent.mouseDown(screen.getByRole("button", { name: "Outside" }));
    expect(menu()).toBeNull();
    fireEvent.click(caret);
    fireEvent.click(caret);
    expect(menu()).toBeNull();
    expect(onChoose).not.toHaveBeenCalled();
  });

  it("keeps Run in chat focusable but unavailable with its reason when the host is not Ready", () => {
    const { caret, onChoose } = renderMenu({ chatNote: CHAT_HOST_DOWN_NOTE });
    fireEvent.click(caret);
    const chat = item(/^Run in chat$/);
    expect(chat.getAttribute("aria-disabled")).toBe("true");
    const note = document.getElementById(chat.getAttribute("aria-describedby")!);
    expect(note?.textContent).toBe(CHAT_HOST_DOWN_NOTE);

    fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(document.activeElement).toBe(chat);
    fireEvent.keyDown(chat, { key: "Enter" });
    fireEvent.click(chat);
    expect(onChoose).not.toHaveBeenCalled();
    expect(menu()).not.toBeNull();
  });

  it("names a starting host", () => {
    const { caret } = renderMenu({ chatNote: CHAT_HOST_STARTING_NOTE });
    fireEvent.click(caret);
    expect(screen.getByText(CHAT_HOST_STARTING_NOTE)).toBeTruthy();
  });

  it("marks nothing as the default while the default is unknown", () => {
    const { caret } = renderMenu({ defaultHost: null });
    fireEvent.click(caret);
    expect(screen.queryByText(/\(default\)/)).toBeNull();
  });

  it("holds the caret while a launch is pending and closes an open menu", () => {
    const { caret, view, onChoose } = renderMenu();
    fireEvent.click(caret);
    expect(menu()).not.toBeNull();
    view.rerender(
      <RunHostMenu defaultHost="terminal" chatNote={null} onChoose={onChoose} pending label="Run item" />,
    );
    expect(menu()).toBeNull();
    const held = screen.getByRole("button", { name: "Choose where to run" });
    expect(held.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(held);
    fireEvent.keyDown(held, { key: "ArrowDown", altKey: true });
    expect(menu()).toBeNull();
  });

  it("returns focus to the caret when a launch started elsewhere closes the menu under focus", () => {
    const { caret, view, onChoose } = renderMenu();
    fireEvent.keyDown(caret, { key: "ArrowDown" });
    expect(document.activeElement).toBe(item(/^Run in terminal/));
    view.rerender(
      <div>
        <RunHostMenu defaultHost="terminal" chatNote={null} onChoose={onChoose} pending label="Run item" />
        <button type="button">Outside</button>
      </div>,
    );
    expect(menu()).toBeNull();
    expect(document.activeElement).toBe(caret);
  });

  it("moves focus with the pointer, so one row is lit and Enter chooses it", () => {
    const { caret, onChoose } = renderMenu();
    fireEvent.click(caret);
    const chat = item(/^Run in chat$/);
    fireEvent.pointerMove(chat);
    expect(document.activeElement).toBe(chat);
    fireEvent.keyDown(chat, { key: "Enter" });
    expect(onChoose).toHaveBeenCalledWith("t3_thread");
  });

  it("lists a blocked Board Mac disabled with its reason after a separator, reachable by keyboard and never chosen", () => {
    const onChooseBoard = vi.fn();
    const onOpen = vi.fn();
    const reason = "Mac mini doesn’t accept launches. Turn on Accept launches from other machines in Settings on Mac mini.";
    const { caret } = renderMenu({
      offerChat: false,
      onChooseBoard,
      onOpen,
      boardDestinations: [
        { macId: "mini", name: "Mac mini", availability: { kind: "blocked", tone: "attention", reason } },
        { macId: "office", name: "Office Mac", availability: { kind: "blocked", tone: "checking", reason: "Checking Office Mac…" } },
        { macId: "studio", name: "Studio Mac", availability: { kind: "eligible" } },
      ],
    });
    fireEvent.keyDown(caret, { key: "ArrowDown" });
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(screen.getAllByRole("separator")).toHaveLength(1);

    const mini = item(/^Run on Mac mini$/);
    expect(mini.getAttribute("aria-disabled")).toBe("true");
    expect(mini.getAttribute("data-run-board-mac")).toBe("mini");
    expect(mini).toHaveAccessibleDescription(reason);
    expect(document.getElementById(mini.getAttribute("aria-describedby")!)?.className).toContain("text-lifecycle-attention");
    const office = item(/^Run on Office Mac$/);
    expect(document.getElementById(office.getAttribute("aria-describedby")!)?.className).toContain("text-text-muted");

    fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    expect(document.activeElement).toBe(mini);
    fireEvent.keyDown(mini, { key: "Enter" });
    fireEvent.keyDown(mini, { key: " " });
    fireEvent.click(mini);
    expect(onChooseBoard).not.toHaveBeenCalled();
    expect(menu()).not.toBeNull();

    const studio = item(/^Run on Studio Mac$/);
    expect(studio.getAttribute("aria-disabled")).toBeNull();
    expect(studio.getAttribute("aria-describedby")).toBeNull();
    fireEvent.keyDown(mini, { key: "End" });
    expect(document.activeElement).toBe(studio);
    fireEvent.keyDown(studio, { key: "Enter" });
    expect(onChooseBoard).toHaveBeenCalledWith({ macId: "studio", name: "Studio Mac" });
  });

  it("moves focus with the pointer onto an unavailable item too", () => {
    const { caret } = renderMenu({ chatNote: CHAT_HOST_DOWN_NOTE });
    fireEvent.click(caret);
    const chat = item(/^Run in chat$/);
    fireEvent.pointerMove(chat);
    expect(document.activeElement).toBe(chat);
  });
});
