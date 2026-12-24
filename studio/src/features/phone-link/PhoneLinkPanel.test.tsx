import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  installPhoneLink,
  linkedPhone,
  phoneLinkStatus,
  uninstallPhoneLink,
  type FakePhoneLink,
} from "../../test/phoneLinkFixture";
import { PhoneLinkPanel } from "./PhoneLinkPanel";
import { resetPhoneLinkStoreForTests } from "./phoneLinkStore";

const SWITCH = "Let the Ticketry phone app connect to this Mac";

async function renderPanel(status = phoneLinkStatus()): Promise<FakePhoneLink> {
  const link = installPhoneLink(status);
  render(<PhoneLinkPanel t3SectionBelow />);
  await screen.findByRole("switch", { name: SWITCH });
  return link;
}

/** Shows a code under fake time, so a test can move the clock past it. */
async function showCode(): Promise<void> {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  fireEvent.click(screen.getByRole("button", { name: "Add phone" }));
  await screen.findByTestId("phone-link-code");
}

const pass = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });

describe("Settings > Phone: Ticketry on your phone", () => {
  beforeEach(resetPhoneLinkStoreForTests);
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
    uninstallPhoneLink();
    resetPhoneLinkStoreForTests();
  });

  it("shows nothing where the runtime has no phone link", () => {
    const { container } = render(<PhoneLinkPanel t3SectionBelow />);
    expect(container.innerHTML).toBe("");
  });

  it("is off with one switch and the warning, and offers no code until it is on", async () => {
    const link = await renderPanel(phoneLinkStatus({ enabled: false, listening: false }));
    const toggle = screen.getByRole("switch", { name: SWITCH });
    expect(toggle).not.toBeChecked();
    expect(toggle).toHaveAccessibleDescription(/can direct agents that run commands on this Mac/);
    expect(screen.getByText("Off. No phone can connect.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Add phone" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Phones paired with Ticketry" })).toBeNull();

    fireEvent.click(toggle);
    expect(await screen.findByText("On. Paired phones can connect.")).toBeTruthy();
    expect(link.setEnabled).toHaveBeenCalledWith(true);
    expect(toggle).toBeChecked();
    expect(screen.getByRole("button", { name: "Add phone" })).toBeTruthy();
    expect(screen.getByText("No phone is paired yet.")).toBeTruthy();
  });

  it("puts the switch back and says why when it could not be changed", async () => {
    const link = await renderPanel(phoneLinkStatus({ enabled: false, listening: false }));
    link.setEnabled.mockRejectedValueOnce(new Error("The settings file is read-only."));
    fireEvent.click(screen.getByRole("switch", { name: SWITCH }));
    expect(await screen.findByRole("alert"))
      .toHaveTextContent("The switch could not be changed. The settings file is read-only.");
    expect(screen.getByRole("switch", { name: SWITCH })).not.toBeChecked();
  });

  it("shows the code, its time, this Mac's address and the exact Tailscale command", async () => {
    await renderPanel();
    await showCode();
    expect(screen.getByTestId("phone-link-code")).toHaveTextContent("ABCD-2345");
    expect(screen.getByText(/^Expires in (5:00|4:59) · It works once\.$/)).toBeTruthy();
    expect(screen.getByText("http://127.0.0.1:45210")).toBeTruthy();
    expect(screen.getByText("tailscale serve --bg --https=8444 http://127.0.0.1:45210")).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Copy: Run this in Terminal/ })).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Close" }));
  });

  it("copies the code, and says to type it when the clipboard refuses", async () => {
    const writeText = vi.fn(async () => {});
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    try {
      await renderPanel();
      await showCode();
      fireEvent.click(screen.getByRole("button", { name: "Copy code" }));
      expect(await screen.findByRole("button", { name: "Copied" })).toBeTruthy();
      expect(writeText).toHaveBeenCalledWith("ABCD-2345");
      writeText.mockRejectedValueOnce(new Error("refused"));
      fireEvent.click(screen.getByRole("button", { name: "Copied" }));
      expect(await screen.findByText("Could not copy. Type the code instead.")).toBeTruthy();
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("closes the code when a new phone appears, names it and marks its row", async () => {
    const link = await renderPanel(phoneLinkStatus({ devices: [linkedPhone("old", { name: "Old phone" })] }));
    await showCode();
    await pass(2000);
    expect(screen.getByTestId("phone-link-code")).toBeTruthy();

    link.current = { ...link.current, devices: [...link.current.devices, linkedPhone("new", { name: "Kitchen phone" })] };
    await pass(2000);
    expect(screen.queryByTestId("phone-link-code")).toBeNull();
    const paired = screen.getByText("Paired with Kitchen phone.");
    expect(document.activeElement).toContainElement(paired);
    const row = within(screen.getByRole("list", { name: "Phones paired with Ticketry" }))
      .getByText("Kitchen phone").closest("li");
    expect(row?.className).toContain("bg-lifecycle-success/10");
    await pass(3000);
    expect(row?.className).not.toContain("bg-lifecycle-success/10");
  });

  it("does not take a phone that used an earlier code for one that used this code", async () => {
    const link = await renderPanel();
    // It paired after the panel last read the status and before Add phone.
    link.current = { ...link.current, devices: [linkedPhone("late", { name: "Late phone" })] };
    await showCode();
    await pass(4000);
    expect(screen.getByTestId("phone-link-code")).toBeTruthy();
    expect(screen.queryByText("Paired with Late phone.")).toBeNull();
  });

  it("warns in the last minute, then says the code expired and offers a new one", async () => {
    const link = await renderPanel();
    await showCode();
    await pass(245_000);
    expect(screen.getByText(/^Expires in 0:5\d · Expires soon$/)).toBeTruthy();
    await pass(60_000);
    expect(screen.getByText("The code expired before a phone used it.")).toBeTruthy();
    expect(screen.queryByTestId("phone-link-code")).toBeNull();
    const again = screen.getByRole("button", { name: "Show a new code" });
    expect(document.activeElement).toBe(again);
    const reads = link.status.mock.calls.length;
    await pass(10_000);
    expect(link.status).toHaveBeenCalledTimes(reads);
    fireEvent.click(again);
    expect(await screen.findByTestId("phone-link-code")).toBeTruthy();
  });

  it("finds a phone that paired in the code's last second", async () => {
    const link = await renderPanel();
    await showCode();
    await pass(298_500);
    link.current = { ...link.current, devices: [linkedPhone("last", { name: "Last phone" })] };
    await pass(2000);
    expect(screen.getByText("Paired with Last phone.")).toBeTruthy();
  });

  it("closes a code on request and stops looking for a phone", async () => {
    const link = await renderPanel();
    await showCode();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.queryByTestId("phone-link-code")).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Add phone" }));
    const reads = link.status.mock.calls.length;
    await pass(6000);
    expect(link.status).toHaveBeenCalledTimes(reads);
  });

  it("says why no code could be made, and can try again", async () => {
    const link = await renderPanel();
    link.createCode.mockRejectedValueOnce(new Error("The phone link is off."));
    fireEvent.click(screen.getByRole("button", { name: "Add phone" }));
    expect(await screen.findByText("No code could be made. The phone link is off.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Add phone" }));
    expect(await screen.findByTestId("phone-link-code")).toBeTruthy();
  });

  it("lists phones with when they were last seen, and asks before removing one", async () => {
    const link = await renderPanel(phoneLinkStatus({
      devices: [
        linkedPhone("a", { name: "Phone A", lastSeenAt: new Date(Date.now() - 2 * 3_600_000).toISOString() }),
        linkedPhone("b", { name: "Phone B" }),
      ],
    }));
    const list = screen.getByRole("list", { name: "Phones paired with Ticketry" });
    expect(within(list).getByText(/· Last seen 2 hours ago$/)).toBeTruthy();
    expect(within(list).getByText(/· Not used yet$/)).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Remove Phone A" }));
    expect(screen.getByText(/^Remove this phone\? It disconnects at once/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Keep" }));
    expect(link.removeDevice).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Remove Phone A" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove Phone A" }));
    await waitFor(() => expect(screen.queryByText("Phone A")).toBeNull());
    expect(link.removeDevice).toHaveBeenCalledWith("a");
    expect(screen.getAllByText("Phone removed.").length).toBeGreaterThan(0);
    expect(screen.getByText("Phone B")).toBeTruthy();
  });

  it("keeps a phone that could not be removed, with the reason and Retry", async () => {
    const link = await renderPanel(phoneLinkStatus({ devices: [linkedPhone("a", { name: "Phone A" })] }));
    link.removeDevice.mockRejectedValueOnce(new Error("The settings file is read-only."));
    fireEvent.click(screen.getByRole("button", { name: "Remove Phone A" }));
    fireEvent.click(screen.getByRole("button", { name: "Remove Phone A" }));
    expect(await screen.findByText("The phone could not be removed. The settings file is read-only.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(screen.queryByText("Phone A")).toBeNull());
  });

  it("still lets a person remove a phone while it is off", async () => {
    await renderPanel(phoneLinkStatus({ enabled: false, listening: false, devices: [linkedPhone("a")] }));
    expect(screen.getByRole("button", { name: "Remove Test phone" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Add phone" })).toBeNull();
  });

  it("shows why the port could not be opened, offers no code, and can try again", async () => {
    const link = await renderPanel(phoneLinkStatus({
      listening: false,
      problem: "Port 45210 is used by another program.",
    }));
    expect(screen.getByRole("alert"))
      .toHaveTextContent("On, but phones cannot connect. Port 45210 is used by another program.");
    expect(screen.queryByRole("button", { name: "Add phone" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByText("On. Paired phones can connect.")).toBeTruthy();
    expect(link.setEnabled).toHaveBeenCalledWith(true);
  });

  it("shows a problem while it is off without claiming phones should connect", async () => {
    await renderPanel(phoneLinkStatus({
      enabled: false,
      listening: false,
      problem: "The list of paired phones could not be read.",
    }));
    expect(screen.getByText("Off. No phone can connect.")).toBeTruthy();
    expect(screen.getByText("The list of paired phones could not be read.")).toBeTruthy();
    expect(screen.queryByText(/On, but phones cannot connect/)).toBeNull();
    expect(screen.queryByRole("button", { name: "Add phone" })).toBeNull();
  });

  it("says when the settings could not be read, and reads them again", async () => {
    const link = installPhoneLink();
    link.status.mockRejectedValueOnce(new Error("Ticketry is starting."));
    render(<PhoneLinkPanel t3SectionBelow={false} />);
    expect(await screen.findByText("The phone settings could not be read. Ticketry is starting.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(await screen.findByRole("switch", { name: SWITCH })).toBeChecked();
  });

  it("keeps the newer answer when a slow read ends after the switch was changed", async () => {
    const link = await renderPanel();
    await showCode();
    let answer: (value: typeof link.current) => void = () => {};
    const stale = link.current;
    link.status.mockImplementationOnce(() => new Promise((resolve) => { answer = resolve; }));
    await pass(2000);
    fireEvent.click(screen.getByRole("switch", { name: SWITCH }));
    await screen.findByText("Off. No phone can connect.");
    await act(async () => { answer(stale); });
    expect(screen.getByText("Off. No phone can connect.")).toBeTruthy();
    expect(screen.queryByTestId("phone-link-code")).toBeNull();
  });
});
