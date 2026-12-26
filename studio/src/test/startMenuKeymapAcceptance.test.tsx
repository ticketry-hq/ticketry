import { useRef, useState } from "react";
import { act, cleanup, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { useGlobalKeymap } from "../app/navigation/useGlobalKeymap";
import { ModelPicker } from "../features/agent-start/ModelPicker";
import { StartMenu } from "../features/agent-start/StartMenu";
import type { StartMac } from "../features/agent-start/startModel";
import { useClientStore } from "../state/clientStore";

/**
 * The start box sits in the ticket's active tab body. Reached by keyboard
 * (dive, then Tab) that body is not engaged, so the app-wide capture listener
 * claims ArrowUp and Shift+Tab before the box's menus see them unless they
 * opt out.
 */
describe("Start box menus under the app-wide keymap", () => {
  const { editViewZone, editViewBodyEngaged } = useClientStore.getState();
  const zone = () => useClientStore.getState().editViewZone;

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
    renderHook(() => useGlobalKeymap());
    render(
      <StartMenu
        title="Where it runs"
        label="Runs in chat"
        items={[
          { key: "chat", label: "In chat", checked: true, onChoose: vi.fn() },
          { key: "terminal", label: "In terminal", checked: false, onChoose: vi.fn() },
        ]}
      >
        In chat
      </StartMenu>,
    );
    const button = screen.getByRole("button", { name: "Runs in chat" });
    button.focus();
    return button;
  }

  const item = (name: string) => screen.getByRole("menuitemradio", { name });

  it("Up on the closed button opens the menu on the current choice, and the zone stays put", () => {
    const button = mount();
    fireEvent.keyDown(button, { key: "ArrowUp" });

    expect(button).toHaveAttribute("aria-expanded", "true");
    expect(item("In chat")).toHaveFocus();
    expect(zone()).toBe("active-tab-body");
  });

  it("Up and Down move inside the open menu, wrapping", () => {
    const button = mount();
    fireEvent.keyDown(button, { key: "ArrowDown" });
    fireEvent.keyDown(item("In chat"), { key: "ArrowUp" });
    expect(item("In terminal")).toHaveFocus();
    fireEvent.keyDown(item("In terminal"), { key: "ArrowDown" });
    expect(item("In chat")).toHaveFocus();
    expect(zone()).toBe("active-tab-body");
  });

  it("Shift+Tab inside the menu closes it and returns to the button, not the next zone", () => {
    const button = mount();
    fireEvent.keyDown(button, { key: "ArrowDown" });
    fireEvent.keyDown(item("In chat"), { key: "Tab", shiftKey: true });

    expect(screen.queryByRole("menu")).toBeNull();
    expect(button).toHaveFocus();
    expect(zone()).toBe("active-tab-body");
  });

  it("Shift+Tab on the closed button still cycles the zone, as on every other body button", () => {
    fireEvent.keyDown(mount(), { key: "Tab", shiftKey: true });
    expect(zone()).not.toBe("active-tab-body");
  });

  it("the model picker keeps Shift+Tab and Escape, wherever focus is inside it", () => {
    const mac: StartMac = {
      macId: "mac-1", name: "This Mac", isLocal: true, blocked: null, models: "known", accounts: [],
    };
    function Picker() {
      const trigger = useRef<HTMLButtonElement>(null);
      const [open, setOpen] = useState(true);
      return (
        <>
          <button ref={trigger} type="button">Model</button>
          {open ? (
            <ModelPicker
              mac={mac} current={null} favorites={[]} triggerRef={trigger}
              onChoose={vi.fn()} onToggleFavorite={vi.fn()} onClose={() => setOpen(false)}
            />
          ) : null}
        </>
      );
    }
    renderHook(() => useGlobalKeymap());
    render(<Picker />);

    fireEvent.keyDown(screen.getByRole("combobox", { name: "Search models" }), { key: "Tab", shiftKey: true });
    expect(zone()).toBe("active-tab-body");
    const favourites = screen.getByRole("button", { name: "Favourites" });
    favourites.focus();
    fireEvent.keyDown(favourites, { key: "ArrowUp" });
    expect(zone()).toBe("active-tab-body");
    fireEvent.keyDown(favourites, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "Choose a model" })).toBeNull();
    expect(screen.getByRole("button", { name: "Model" })).toHaveFocus();
  });
});
