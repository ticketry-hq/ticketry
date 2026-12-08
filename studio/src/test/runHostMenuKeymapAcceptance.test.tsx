import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useGlobalKeymap } from "../app/navigation/useGlobalKeymap";
import { RunHostMenu } from "../features/agents/run-host";
import { useClientStore } from "../state/clientStore";

/**
 * S6 review #0: the host menu and its caret live in the ticket's details,
 * the active tab body. Reached by keyboard (dive, then Tab) the body is not
 * engaged, so the app-wide capture listener claims ArrowUp and Shift+Tab
 * before the caret or menu see them unless they opt out.
 */
describe("Run host menu under the app-wide keymap", () => {
  const { editViewZone, editViewBodyEngaged } = useClientStore.getState();

  beforeEach(() => {
    act(() => {
      useClientStore.getState().setEditViewZone("active-tab-body");
      useClientStore.getState().setEditViewBodyEngaged(false);
    });
  });

  afterEach(() => {
    cleanup();
    act(() => useClientStore.setState({ editViewZone, editViewBodyEngaged }));
  });

  function mount() {
    const onChoose = vi.fn();
    renderHook(() => useGlobalKeymap());
    render(
      <RunHostMenu defaultHost="terminal" chatNote={null} onChoose={onChoose} pending={false} label="Run item" />,
    );
    const caret = screen.getByRole("button", { name: "Choose where to run" });
    caret.focus();
    return { caret, onChoose };
  }

  const item = (name: RegExp) => screen.getByRole("menuitem", { name });

  it("Up on the caret opens the menu on the last item, and the zone stays put", () => {
    const { caret } = mount();
    fireEvent.keyDown(caret, { key: "ArrowUp" });

    expect(caret.getAttribute("aria-expanded")).toBe("true");
    expect(document.activeElement).toBe(item(/^Run in chat$/));
    expect(useClientStore.getState().editViewZone).toBe("active-tab-body");
  });

  it("Up and Down move inside the open menu, wrapping", () => {
    const { caret } = mount();
    fireEvent.keyDown(caret, { key: "ArrowDown" });
    const terminal = item(/^Run in terminal \(default\)$/);
    const chat = item(/^Run in chat$/);
    expect(document.activeElement).toBe(terminal);

    fireEvent.keyDown(terminal, { key: "ArrowUp" });
    expect(document.activeElement).toBe(chat);
    fireEvent.keyDown(chat, { key: "ArrowDown" });
    expect(document.activeElement).toBe(terminal);
    expect(useClientStore.getState().editViewZone).toBe("active-tab-body");
  });

  it("Shift+Tab inside the menu closes it and returns focus to the caret, not the next zone", () => {
    const { caret } = mount();
    fireEvent.keyDown(caret, { key: "ArrowDown" });
    fireEvent.keyDown(item(/^Run in terminal/), { key: "Tab", shiftKey: true });

    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(caret);
    expect(useClientStore.getState().editViewZone).toBe("active-tab-body");
  });

  it("Shift+Tab on the closed caret still cycles the zone, as on every other body button", () => {
    const { caret } = mount();
    fireEvent.keyDown(caret, { key: "Tab", shiftKey: true });

    expect(useClientStore.getState().editViewZone).not.toBe("active-tab-body");
  });
});
