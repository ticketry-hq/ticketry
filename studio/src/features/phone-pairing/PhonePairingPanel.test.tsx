import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PhoneAccessFailure, type PhoneOverview } from "../../runtime";
import {
  hostStatus,
  installPhoneRuntime,
  phoneOverview,
  uninstallPhoneRuntime,
} from "../../test/phoneAccessFixture";
import { resetChatHostStatusForTests } from "../agent-chat/chatHostStatus";
import { resetChatHostInstallForTests } from "../agent-chat/chatHostInstall";
import { fakeInstallRuntime, installStatus } from "../../test/chatHostInstallFixture";
import { resetPhoneAccessStoreForTests } from "./phoneAccessStore";
import { NOT_STARTED_REREAD_MS, PhonePairingPanel } from "./PhonePairingPanel";

/** The managed chat host's Off sentence (Phase 5 D-51): no variable named. */
const HOST_OFF = "Ticketry could not reach the chat host. Restart it, or restart Ticketry.";

function refusing(code: string) {
  return async (): Promise<PhoneOverview> => {
    throw new PhoneAccessFailure(code);
  };
}

describe("Settings > Phone panel", () => {
  beforeEach(() => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    resetChatHostStatusForTests();
    resetPhoneAccessStoreForTests();
  });

  afterEach(() => {
    cleanup();
    uninstallPhoneRuntime();
    resetPhoneAccessStoreForTests();
    resetChatHostStatusForTests();
    resetChatHostInstallForTests();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("says it needs the desktop app when there is no phone runtime", () => {
    render(<PhonePairingPanel />);
    expect(screen.getByRole("heading", { name: "Phone" })).toBeTruthy();
    expect(screen.getByText("Phone pairing needs the Ticketry desktop app.")).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("says chat is not part of this build", async () => {
    installPhoneRuntime(refusing("chatNotBuilt"));
    render(<PhonePairingPanel />);
    expect(await screen.findByText("Chat is not part of this build.")).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it.each([
    ["needsMacOS14", "Phone pairing needs macOS 14 or later, as the chat host does."],
    ["configInvalid", "The chat host settings could not be read, so it did not start. Fix them and restart Ticketry; the log names the problem."],
    ["dataDirNotOwned", "Another Ticketry is using this data folder, so this one does not run the chat host. Pair phones from that one."],
    ["stopping", "Ticketry is quitting."],
    ["notConfigured", HOST_OFF],
  ])("shows no route, Pair or list when there is no chat host: %s", async (reason, sentence) => {
    installPhoneRuntime(refusing(`noChatHost.${reason}`));
    render(<PhonePairingPanel />);
    expect(await screen.findByText(sentence)).toBeTruthy();
    expect(screen.queryByRole("radiogroup")).toBeNull();
    expect(screen.queryByRole("button", { name: /pairing code/ })).toBeNull();
  });

  it("shows not installed with its Download action when the chat host is not set up (Phase 5)", async () => {
    const install = fakeInstallRuntime(installStatus("notInstalled"));
    installPhoneRuntime(refusing("noChatHost.notConfigured"), hostStatus("off"), install.runtime);
    render(<PhonePairingPanel />);
    expect(await screen.findByText(/^Chat host is not installed\./)).toBeTruthy();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Download chat host (150 MB)" }));
    });
    expect(install.calls).toEqual(["install"]);
    expect(screen.queryByText(/TICKETRY_T3_EXECUTABLE/)).toBeNull();
  });

  it("reads Checking for notStarted, reads once more after 5 s, then shows not set up", async () => {
    vi.useFakeTimers();
    const fake = installPhoneRuntime(refusing("noChatHost.notStarted"));
    render(<PhonePairingPanel />);
    await act(async () => { await vi.advanceTimersByTimeAsync(300); });
    expect(screen.getByText("Checking the chat host…")).toBeTruthy();
    await act(async () => { await vi.advanceTimersByTimeAsync(NOT_STARTED_REREAD_MS); });
    expect(fake.phone.read).toHaveBeenCalledTimes(2);
    expect(screen.getByText(HOST_OFF)).toBeTruthy();
  });

  it("shows Checking while the first read is out, and a failed read with Retry", async () => {
    let fail: ((error: unknown) => void) | null = null;
    const fake = installPhoneRuntime(() => new Promise((_done, reject) => { fail = reject; }));
    render(<PhonePairingPanel />);
    expect(await screen.findByText("Checking the chat host…")).toBeTruthy();
    await act(async () => fail?.(new PhoneAccessFailure("timedOut")));
    expect(screen.getByRole("alert").textContent).toContain("Phone settings could not be read. The T3 program did not answer in time.");
    fake.phone.read.mockResolvedValue(phoneOverview());
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByRole("button", { name: "Show pairing code" })).toBeTruthy();
  });

  it("lays out Route, Pair a phone and Paired phones when the host is Ready", async () => {
    installPhoneRuntime();
    render(<PhonePairingPanel />);
    expect(await screen.findByRole("radiogroup", { name: "How your phone reaches this Mac" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Show pairing code" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Paired phones" })).toBeTruthy();
    expect(screen.getByText("No phones paired yet. Pairing codes appear above.")).toBeTruthy();
  });

  it.each([
    [hostStatus("failed", "gaveUp"), /Retry/],
    [hostStatus("unreachable"), "Chat host is not responding. The agent may still be running."],
    [{ state: "versionMismatch", reason: null, found: "0.1.13", expected: "0.1.14" } as const, /Chat host version does not match/],
  ])("shows the chat tab's host sentence and keeps the route editable: %o", async (status, text) => {
    installPhoneRuntime(phoneOverview({ host: status, devices: null }), status);
    render(<PhonePairingPanel />);
    expect(await screen.findByText("Pairing and paired phones appear when the chat host is running.")).toBeTruthy();
    expect(screen.getByRole("radiogroup")).toBeTruthy();
    if (typeof text === "string") expect(screen.getByText(text)).toBeTruthy();
    else expect(screen.getAllByText(text).length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Show pairing code" })).toBeNull();
  });

  it("withdraws a shown code when the host leaves Ready, and reads again when it is back", async () => {
    const fake = installPhoneRuntime();
    render(<PhonePairingPanel />);
    fireEvent.click(await screen.findByRole("button", { name: "Show pairing code" }));
    expect(await screen.findByRole("img", { name: /Pairing code for the T3 app/ })).toBeTruthy();
    act(() => fake.report(hostStatus("unreachable")));
    expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("pair-1");
    expect(screen.queryByRole("img")).toBeNull();
    const reads = fake.phone.read.mock.calls.length;
    act(() => fake.report(hostStatus("ready")));
    await waitFor(() => expect(fake.phone.read.mock.calls.length).toBe(reads + 1));
  });

  it("listens for T3 Connect refreshes before it reads", async () => {
    const fake = installPhoneRuntime();
    render(<PhonePairingPanel />);
    await screen.findByRole("radiogroup");
    expect(fake.phone.subscribeConnectStatus.mock.invocationCallOrder[0])
      .toBeLessThan(fake.phone.read.mock.invocationCallOrder[0] ?? 0);
  });
});
