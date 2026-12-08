import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import ToastHost from "./ToastHost";
import { toast, useToastStore } from "./toastStore";

afterEach(() => {
  useToastStore.setState({ toasts: [] });
  vi.useRealTimers();
});

describe("toast ways forward", () => {
  it("keeps a toast with actions until one is taken, then closes it and runs it", () => {
    vi.useFakeTimers();
    const run = vi.fn();
    toast.error("Agent run could not be started: Chat host is not running.", [
      { label: "Run in terminal", run },
    ]);
    render(<ToastHost />);
    act(() => void vi.advanceTimersByTime(60_000));

    fireEvent.click(screen.getByRole("button", { name: "Run in terminal" }));

    expect(run).toHaveBeenCalledTimes(1);
    expect(useToastStore.getState().toasts).toEqual([]);
  });

  it("asks before an action that cannot be undone, and Keep goes back", () => {
    const run = vi.fn();
    toast.warning("Moved to Implement, but the agent did not start.", [
      { label: "End previous chat run", confirm: { label: "End chat" }, run },
    ]);
    render(<ToastHost />);
    const warning = screen.getByTestId("toast-warning");
    expect(warning.getAttribute("role")).toBe("alert");

    fireEvent.click(screen.getByRole("button", { name: "End previous chat run" }));
    expect(screen.getByRole("button", { name: "End chat" })).toBe(document.activeElement);
    fireEvent.click(screen.getByRole("button", { name: "Keep" }));
    expect(run).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "End previous chat run" }));
    fireEvent.click(screen.getByRole("button", { name: "End chat" }));
    expect(run).toHaveBeenCalledTimes(1);
    expect(useToastStore.getState().toasts).toEqual([]);
  });

  it("times out a warning without actions like an error", () => {
    vi.useFakeTimers();
    toast.warning("Moved.");
    vi.advanceTimersByTime(4_000);
    expect(useToastStore.getState().toasts).toHaveLength(1);
    vi.advanceTimersByTime(4_000);
    expect(useToastStore.getState().toasts).toHaveLength(0);
  });
});
