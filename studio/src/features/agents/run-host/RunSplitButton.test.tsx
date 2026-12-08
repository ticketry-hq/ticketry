import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { RunSplitButton, type RunSplitButtonProps } from "./RunSplitButton";

function renderSplit(props: Partial<RunSplitButtonProps> = {}) {
  const onRun = vi.fn();
  const onChoose = vi.fn();
  render(
    <RunSplitButton
      name="Run item"
      pending={false}
      onRun={onRun}
      onChoose={onChoose}
      override={{ offered: true, defaultHost: "terminal", chatNote: null }}
      {...props}
    >
      Run
    </RunSplitButton>,
  );
  return { onRun, onChoose };
}

describe("Run split button", () => {
  it("runs with no host from the main part and with the chosen host from the menu", () => {
    const { onRun, onChoose } = renderSplit();
    fireEvent.click(screen.getByRole("button", { name: "Run item" }));
    expect(onRun).toHaveBeenCalledWith();

    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Run in terminal (default)" }));
    expect(onChoose).toHaveBeenCalledWith("terminal");
  });

  it("offers no caret when the override is not offered", () => {
    renderSplit({ override: { offered: false } });
    expect(screen.getByRole("button", { name: "Run item" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Choose where to run" })).toBeNull();
  });

  it("holds both parts while pending, still focusable", () => {
    const { onRun } = renderSplit({ pending: true });
    const main = screen.getByRole("button", { name: "Run item" });
    expect(main.getAttribute("aria-busy")).toBe("true");
    expect(main.getAttribute("aria-disabled")).toBe("true");
    expect(main.hasAttribute("disabled")).toBe(false);
    fireEvent.click(main);
    expect(onRun).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: "Choose where to run" }).getAttribute("aria-disabled"),
    ).toBe("true");
  });
});
