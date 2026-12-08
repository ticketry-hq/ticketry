import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { RunHostOverride } from "../../../../../features/agents/run-host";
import type { WorkItem } from "../../../../../shared/api/types";

const startRunNow = vi.fn();
let pending = false;
let override: RunHostOverride = { offered: true, defaultHost: "terminal", chatNote: null };

vi.mock("../../../../../features/work-items", () => ({
  isRunNowEligible: () => true,
  startRunNow: (...args: unknown[]) => startRunNow(...args),
  useRunNowPending: () => pending,
  useRunNowTransitions: () => [],
}));
vi.mock("../../../../navigation/useGlobalShortcutLabel", () => ({
  useGlobalShortcutLabel: () => "R",
}));
vi.mock("../../../../../features/agents/run-host", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../../../features/agents/run-host")>()),
  useRunHostOverride: () => override,
}));

const { RunNowAction } = await import("./RunNowAction");

const item = { id: "item-1", project_id: "project-1", issue_type: "story" } as WorkItem;

function renderRunNow() {
  render(<RunNowAction item={item} moduleId="module-1" states={[]} issueTypes={[]} />);
}

beforeEach(() => {
  startRunNow.mockReset();
  pending = false;
  override = { offered: true, defaultHost: "terminal", chatNote: null };
});

describe("Run now host override", () => {
  it("sends no host from the main part, so Rust resolves the default", () => {
    renderRunNow();
    fireEvent.click(screen.getByRole("button", { name: "Run now" }));
    expect(startRunNow).toHaveBeenCalledWith(item, "module-1");
  });

  it("passes the host chosen in the menu", () => {
    renderRunNow();
    fireEvent.click(screen.getByRole("button", { name: "Choose where to run" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Run in chat" }));
    expect(startRunNow).toHaveBeenCalledWith(item, "module-1", "t3_thread");
  });

  it("offers no caret when the chat host is off or in the browser", () => {
    override = { offered: false };
    renderRunNow();
    expect(screen.getByRole("button", { name: "Run now" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Choose where to run" })).toBeNull();
  });

  it("reads 'Running now…', named so, and holds the caret while pending", () => {
    pending = true;
    renderRunNow();
    const main = screen.getByRole("button", { name: "Running now…" });
    expect(main.textContent).toBe("Running now…");
    expect(main.getAttribute("aria-busy")).toBe("true");
    expect(
      screen.getByRole("button", { name: "Choose where to run" }).getAttribute("aria-disabled"),
    ).toBe("true");
  });
});
