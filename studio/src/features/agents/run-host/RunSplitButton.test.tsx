import { fireEvent, render, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { describe, expect, it, vi } from "vitest";
import { RunSplitButton, type RunSplitButtonProps } from "./RunSplitButton";

function renderSplit(props: Partial<RunSplitButtonProps> = {}) {
  const onRun = vi.fn();
  const onChoose = vi.fn();
  const element = (next: Partial<RunSplitButtonProps> = {}): ReactElement => (
    <RunSplitButton
      name="Run item"
      pendingLabel="Starting…"
      pending={false}
      onRun={onRun}
      onChoose={onChoose}
      override={{ offered: true, defaultHost: "terminal", chatNote: null }}
      {...props}
      {...next}
    >
      Run
    </RunSplitButton>
  );
  const view = render(element());
  return { onRun, onChoose, rerender: (next: Partial<RunSplitButtonProps>) => view.rerender(element(next)) };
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

  it("keeps the caret for a Board Mac that cannot take the run, without a chat host", () => {
    renderSplit({
      override: { offered: false },
      onChooseBoard: vi.fn(),
      boardDestinations: [{ macId: "mini", name: "Mac mini", availability: { kind: "blocked", tone: "checking", reason: "Checking Mac mini…" } }],
    });
    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    expect(screen.getByRole("menuitem", { name: "Run in terminal (default)" })).toBeTruthy();
    expect(screen.getByRole("menuitem", { name: "Run on Mac mini" })).toHaveAccessibleDescription("Checking Mac mini…");
  });

  it("holds both parts while pending, still focusable, named by the visible pending text", () => {
    const { onRun } = renderSplit({ pending: true });
    const main = screen.getByRole("button", { name: "Starting…" });
    expect(main.getAttribute("aria-busy")).toBe("true");
    expect(main.getAttribute("aria-disabled")).toBe("true");
    expect(main.hasAttribute("disabled")).toBe(false);
    fireEvent.click(main);
    expect(onRun).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: "Choose where to run" }).getAttribute("aria-disabled"),
    ).toBe("true");
  });

  it("announces the start politely, from a status region that was already there", () => {
    const { rerender } = renderSplit();
    const region = () => document.querySelector("[data-run-split-status]");
    const status = region();
    expect(status?.getAttribute("aria-live")).toBe("polite");
    expect(status?.textContent).toBe("");
    rerender({ pending: true });
    expect(region()).toBe(status);
    expect(status?.textContent).toBe("Run item: Starting…");
  });

  it("returns focus to the main part when the host menu goes away under focus", () => {
    const { rerender } = renderSplit();
    fireEvent.keyDown(screen.getByRole("button", { name: "Choose where to run" }), { key: "ArrowDown" });
    expect(document.activeElement?.getAttribute("role")).toBe("menuitem");
    rerender({ override: { offered: false } });
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Run item" }));
  });

  it("leaves focus alone when the host menu goes away without it", () => {
    const { rerender } = renderSplit();
    const outside = document.createElement("button");
    document.body.append(outside);
    outside.focus();
    rerender({ override: { offered: false } });
    expect(document.activeElement).toBe(outside);
    outside.remove();
  });
});
