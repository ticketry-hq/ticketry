import { act, cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  everyInstallStatus,
  failedStatus,
  fakeInstallRuntime,
  installChatHostRuntime,
  installStatus,
  uninstallChatHostRuntime,
  type FakeInstall,
} from "../../test/chatHostInstallFixture";
import { resetChatHostInstallForTests } from "./chatHostInstall";
import { installCopyFor } from "./chatHostInstallCopy";
import { ChatHostInstallPanel } from "./ChatHostInstallPanel";
import { resetChatHostStatusForTests } from "./chatHostStatus";

async function mount(install: FakeInstall | null, host?: Parameters<typeof installChatHostRuntime>[1]) {
  const fakes = installChatHostRuntime(install, host);
  const view = render(<ChatHostInstallPanel />);
  await act(async () => {
    for (let tick = 0; tick < 6; tick += 1) await Promise.resolve();
  });
  return { ...fakes, view };
}

const status = () => screen.getByTestId("chat-host-install-status");
const panel = () => screen.getByTestId("chat-host-install-panel");

/** Every live region's role and text, in order: what a screen reader is told. */
function liveText(root: HTMLElement): string {
  return [...root.querySelectorAll('[role="status"],[role="alert"]')]
    .map((node) => `${node.getAttribute("role")}:${node.textContent}`)
    .join("|");
}

const alertRegion = () => panel().querySelector<HTMLElement>('[role="alert"]');

describe("Settings > Conversations, Chat host panel", () => {
  beforeEach(() => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
  });

  afterEach(() => {
    cleanup();
    resetChatHostInstallForTests();
    resetChatHostStatusForTests();
    uninstallChatHostRuntime();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("renders nothing without an install member (browser) or before macOS 14", async () => {
    await mount(null);
    expect(screen.queryByTestId("chat-host-install-panel")).toBeNull();
    cleanup();
    resetChatHostInstallForTests();
    await mount(fakeInstallRuntime(installStatus("unsupported")));
    expect(screen.queryByTestId("chat-host-install-panel")).toBeNull();
  });

  it("renders nothing in an attached launch: nothing is installed there", async () => {
    await mount(fakeInstallRuntime(installStatus("attached")));
    expect(screen.queryByTestId("chat-host-install-panel")).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("draws every state with a sentence; errors carry an icon and an alert", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    await mount(install);
    for (const next of everyInstallStatus()) {
      // An attached launch draws no install panel: Settings shows the Chat server block (Phase 6 S7).
      if (next.state === "unsupported" || next.state === "checking" || next.state === "attached") continue;
      act(() => install.emit(next));
      expect(status().textContent, next.state).toBeTruthy();
      const error = next.state === "failed" || next.state === "damaged";
      // Errors are read from the always-mounted alert region, the rest from the status region.
      expect(alertRegion()?.textContent, next.state).toBe(error ? installCopyFor(next).sentence : "");
      expect(screen.queryByTestId("agent-chat-icon-error") !== null, next.state).toBe(error);
    }
  });

  it("shows nothing for a second, then Checking the chat host…", async () => {
    vi.useFakeTimers();
    await mount(fakeInstallRuntime(installStatus("checking")));
    expect(status()).toHaveTextContent("");
    act(() => vi.advanceTimersByTime(1000));
    expect(status()).toHaveTextContent("Checking the chat host…");
  });

  it("keeps the keyboard on the one button as Download becomes Cancel, then Resume download", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    await mount(install);
    const download = screen.getByRole("button", { name: "Download chat host (150 MB)" });
    download.focus();
    await act(async () => fireEvent.click(download));
    expect(install.calls).toEqual(["install"]);
    act(() => install.emit(installStatus("downloading")));
    const cancel = screen.getByRole("button", { name: "Cancel" });
    expect(cancel).toBe(download);
    expect(document.activeElement).toBe(cancel);
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "39");
    await act(async () => fireEvent.click(cancel));
    act(() => install.emit(installStatus("notInstalled", { partialBytes: 58_100_000 })));
    expect(screen.getByRole("button", { name: "Resume download" })).toBe(download);
    expect(document.activeElement).toBe(download);
    expect(status()).toHaveTextContent("Download paused: 58.1 of 150.2 MB.");
  });

  it("moves focus to the status region when Cancel goes away, then to Retry", async () => {
    const install = fakeInstallRuntime(installStatus("downloading"));
    await mount(install);
    screen.getByRole("button", { name: "Cancel" }).focus();
    act(() => install.emit(installStatus("verifying")));
    expect(document.activeElement).toBe(status());
    expect(screen.getByRole("progressbar")).not.toHaveAttribute("aria-valuenow");
    act(() => install.emit(failedStatus("checksumMismatch")));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Retry" }));
  });

  it("keeps the bar's value while a retry waits", async () => {
    const install = fakeInstallRuntime(installStatus("downloading"));
    await mount(install);
    act(() => install.emit(installStatus("retrying")));
    expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuenow", "39");
    expect(status()).toHaveTextContent("Could not connect. Trying again shortly (retry 1 of 3).");
  });

  it("never takes focus from elsewhere on the page", async () => {
    const install = fakeInstallRuntime(installStatus("downloading"));
    await mount(install);
    const outside = document.createElement("button");
    document.body.append(outside);
    outside.focus();
    act(() => install.emit(failedStatus("offline")));
    expect(document.activeElement).toBe(outside);
    outside.remove();
  });

  it("returns focus to Install from a file… after the chooser is cancelled", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    await mount(install);
    const fromFile = screen.getByRole("button", { name: "Install from a file…" });
    fromFile.focus();
    // The native sheet takes the keyboard; a cancel answers the unchanged status.
    fromFile.blur();
    await act(async () => fireEvent.click(fromFile));
    expect(install.calls).toEqual(["installFromFile"]);
    expect(document.activeElement).toBe(fromFile);
    expect(status()).toHaveTextContent("Chat runs in T3 Code 0.1.14");
  });

  it.each([
    ["unsupported", "Chat needs macOS 14 or later."],
    ["external", "This build uses a chat host Ticketry does not manage."],
    ["notOwned", "Another Ticketry window owns this data folder, so this one cannot install the chat host. Use that window, or quit it and reopen Ticketry."],
    ["busy", "An install is already running."],
  ] as const)("shows a %s refusal inline under the button, until the state changes", async (refusal, text) => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    install.refusals.install = refusal;
    await mount(install);
    const download = screen.getByRole("button", { name: "Download chat host (150 MB)" });
    await act(async () => fireEvent.click(download));
    expect(screen.getByTestId("chat-host-install-refusal")).toHaveTextContent(text);
    expect(screen.getByTestId("chat-host-install-refusal")).toHaveAttribute("role", "alert");
    expect(document.activeElement).toBe(download);
    act(() => install.emit(installStatus("downloading")));
    expect(screen.queryByTestId("chat-host-install-refusal")).toBeNull();
  });

  it("shows the host line under installed: Ready, or the managed unknown copy with Restart chat host", async () => {
    const ready = await mount(fakeInstallRuntime(installStatus("installed")));
    expect(status()).toHaveTextContent("Chat host installed (T3 Code 0.1.14).");
    expect(screen.getByTestId("chat-host-line")).toHaveTextContent("Chat host ready");
    act(() => ready.reportHost({ state: "starting", reason: null, found: null, expected: null }));
    expect(screen.getByTestId("chat-host-line")).toHaveTextContent("Starting the chat host…");
    cleanup();
    resetChatHostInstallForTests();
    resetChatHostStatusForTests();
    uninstallChatHostRuntime();

    // An installed host Ticketry never heard from (no supervisor this launch).
    vi.useFakeTimers();
    const { restartHost } = await mount(
      fakeInstallRuntime(installStatus("installed")),
      { state: "unknown", reason: null, found: null, expected: null },
    );
    act(() => vi.advanceTimersByTime(5000));
    expect(screen.getByTestId("chat-host-line")).toHaveTextContent(
      "Ticketry could not reach the chat host. Restart it, or restart Ticketry.",
    );
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Restart chat host" })));
    expect(restartHost).toHaveBeenCalledTimes(1);
  });

  it("shows damaged with Reinstall, and runs the reinstall", async () => {
    const install = fakeInstallRuntime(installStatus("damaged"));
    await mount(install);
    expect(status()).toHaveTextContent("The installed chat host changed after it was checked, so Ticketry will not run it.");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Reinstall (150 MB)" })));
    expect(install.calls).toEqual(["reinstall"]);
  });

  // #9: a 150 MB download emits progress up to four times a second.
  it("announces state changes, not each progress tick, and errors through an alert region mounted beforehand", async () => {
    const install = fakeInstallRuntime(installStatus("downloading"));
    await mount(install);
    const downloading = liveText(panel());
    expect(downloading).toContain("Downloading chat host");
    act(() => install.emit(installStatus("downloading", { received: 60_000_000 })));
    expect(status()).toHaveTextContent("Downloading chat host — 60.0 of 150.2 MB");
    expect(liveText(panel())).toBe(downloading);
    act(() => install.emit(installStatus("unpacking")));
    const unpacking = liveText(panel());
    expect(unpacking).not.toBe(downloading);
    act(() => install.emit(installStatus("unpacking", { files: 2000 })));
    expect(status()).toHaveTextContent("Installing — 2,000 of 3,169 files");
    expect(liveText(panel())).toBe(unpacking);
    const alert = alertRegion();
    expect(alert).not.toBeNull();
    expect(alert).toHaveTextContent("");
    act(() => install.emit(failedStatus("checksumMismatch")));
    expect(alertRegion()).toBe(alert);
    expect(alert).toHaveTextContent("The download was not the expected T3 Code 0.1.14");
  });

  // #2: the panel draws the page's own refusal when the command itself throws.
  it("shows the commandFailed line when the install command is rejected", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    install.runtime.install = async () => {
      throw new Error("invoke failed");
    };
    await mount(install);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Download chat host (150 MB)" })));
    expect(screen.getByTestId("chat-host-install-refusal")).toHaveTextContent(
      "Ticketry could not reach its chat host installer. Try again, or restart Ticketry.",
    );
  });

  // #12: Retry publishes Starting at once, which has no button.
  it("keeps the keyboard in the panel when the host line's Retry goes away, then moves it to the next Retry", async () => {
    const { reportHost } = await mount(
      fakeInstallRuntime(installStatus("installed")),
      { state: "failed", reason: "gaveUp", found: null, expected: null },
    );
    const line = screen.getByTestId("chat-host-line");
    const retry = within(line.parentElement!).getByRole("button", { name: "Retry" });
    retry.focus();
    await act(async () => fireEvent.click(retry));
    expect(screen.getByTestId("chat-host-line")).toHaveTextContent("Starting the chat host");
    expect(document.activeElement).not.toBe(document.body);
    expect(document.activeElement).toBe(screen.getByTestId("chat-host-line"));
    act(() => reportHost({ state: "failed", reason: "gaveUp", found: null, expected: null }));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Retry" }));
  });

  // #11: spawnFailed tells the person to reinstall from this panel, so the panel offers it.
  it("offers a confirmed Reinstall when macOS would not run the managed chat host", async () => {
    const install = fakeInstallRuntime(installStatus("installed"));
    await mount(install, { state: "failed", reason: "spawnFailed", found: null, expected: null });
    expect(screen.getByTestId("chat-host-line")).toHaveTextContent("Reinstall it from Settings > Conversations");
    fireEvent.click(screen.getByRole("button", { name: "Reinstall…" }));
    expect(install.calls).toEqual([]);
    const confirm = screen.getByRole("group", { name: "Reinstall the chat host" });
    expect(confirm).toHaveTextContent("Reinstalling deletes the installed T3 Code 0.1.14 and downloads it again (150 MB).");
    const keep = within(confirm).getByRole("button", { name: "Keep it" });
    expect(document.activeElement).toBe(keep);
    fireEvent.click(keep);
    expect(screen.queryByRole("group", { name: "Reinstall the chat host" })).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Reinstall…" }));
    fireEvent.click(screen.getByRole("button", { name: "Reinstall…" }));
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Reinstall (150 MB)" })));
    expect(install.calls).toEqual(["reinstall"]);
  });

  it("offers no Reinstall for an external host, or for other host failures", async () => {
    const { reportHost } = await mount(
      fakeInstallRuntime(installStatus("external")),
      { state: "failed", reason: "spawnFailed", found: null, expected: null },
    );
    expect(screen.queryByRole("button", { name: "Reinstall…" })).toBeNull();
    cleanup();
    resetChatHostInstallForTests();
    resetChatHostStatusForTests();
    uninstallChatHostRuntime();
    void reportHost;
    await mount(fakeInstallRuntime(installStatus("installed")), { state: "failed", reason: "gaveUp", found: null, expected: null });
    expect(screen.queryByRole("button", { name: "Reinstall…" })).toBeNull();
  });
});
