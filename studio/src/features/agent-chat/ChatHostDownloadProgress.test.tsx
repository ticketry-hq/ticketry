import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ChatHostDownloadProgress } from "./ChatHostDownloadProgress";

describe("ChatHostDownloadProgress", () => {
  it("is a determinate progressbar with its value and text", () => {
    render(<ChatHostDownloadProgress label="Chat host install progress" progress={{ percent: 39, valueText: "58.1 of 150.2 MB" }} />);
    const bar = screen.getByRole("progressbar", { name: "Chat host install progress" });
    expect(bar).toHaveAttribute("aria-valuenow", "39");
    expect(bar).toHaveAttribute("aria-valuetext", "58.1 of 150.2 MB");
    expect(screen.getByTestId("chat-host-install-progress-fill")).toHaveStyle({ width: "39%" });
  });

  it("has no aria-valuenow when indeterminate, and moves only where motion is allowed", () => {
    render(<ChatHostDownloadProgress label="Chat host install progress" progress={{ percent: null, valueText: "Checking the download" }} />);
    const bar = screen.getByRole("progressbar");
    expect(bar).not.toHaveAttribute("aria-valuenow");
    expect(bar).toHaveAttribute("aria-valuetext", "Checking the download");
    const fill = screen.getByTestId("chat-host-install-progress-fill");
    // Reduced motion: the only animation is gated by motion-safe.
    expect(fill.className).toContain("motion-safe:animate-pulse");
    expect(fill.className.replace("motion-safe:animate-pulse", "")).not.toMatch(/animate-/);
  });

  // #14: a partial fill reads as a value (Verifying looked like 100% falling to 33%).
  it("draws indeterminate as a full-width hatched track, never a partial fill", () => {
    render(<ChatHostDownloadProgress label="Chat host install progress" progress={{ percent: null, valueText: "Checking the download" }} />);
    const fill = screen.getByTestId("chat-host-install-progress-fill");
    expect(fill.className).toContain("w-full");
    expect(fill.className).not.toMatch(/w-1\/3/);
    expect(fill.className).toContain("repeating-linear-gradient");
    expect(fill).not.toHaveAttribute("style");
  });

});
