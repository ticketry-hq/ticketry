import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { PhoneAccessFailure } from "../../runtime";
import { hostStatus, phoneDevice } from "../../test/phoneAccessFixture";
import { renderPhonePanel, usePhonePanelTestLifecycle } from "./phonePanelTestHarness";

const TWO = [phoneDevice("a"), phoneDevice("b", { deviceType: "iPad", os: "iPadOS 18" })];

describe("Settings > Phone: Paired phones", () => {
  usePhonePanelTestLifecycle();

  it("lists phones in a named list with a labelled Revoke per row", async () => {
    await renderPhonePanel({ devices: TWO });
    const list = screen.getByRole("list", { name: "Paired phones" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    expect(within(list).getByText("iPhone · iOS 18")).toBeTruthy();
    expect(within(list).getAllByText(/^Paired \d+ \w+ · Last connected Never$/)).toHaveLength(2);
    expect(screen.getByRole("button", { name: "Revoke iPad · iPadOS 18" })).toBeTruthy();
  });

  it("confirms a revoke in the row, focuses Keep, and Escape keeps the phone", async () => {
    await renderPhonePanel({ devices: TWO });
    fireEvent.click(screen.getByRole("button", { name: "Revoke iPhone · iOS 18" }));
    expect(screen.getByText("Revoke this phone? It will need a new code to connect again.")).toBeTruthy();
    const keep = screen.getByRole("button", { name: "Keep" });
    expect(document.activeElement).toBe(keep);
    fireEvent.keyDown(keep, { key: "Escape" });
    await waitFor(() => expect(document.activeElement)
      .toBe(screen.getByRole("button", { name: "Revoke iPhone · iOS 18" })));
  });

  it("removes a revoked phone, says so and focuses the next Revoke", async () => {
    const fake = await renderPhonePanel({ devices: TWO });
    fake.phone.revokeDevice.mockResolvedValue({ outcome: "revoked", devices: [TWO[1]!] });
    fireEvent.click(screen.getByRole("button", { name: "Revoke iPhone · iOS 18" }));
    fireEvent.click(screen.getByRole("button", { name: "Revoke iPhone · iOS 18" }));
    expect(await screen.findAllByText("Phone revoked.")).toBeTruthy();
    expect(fake.phone.revokeDevice).toHaveBeenCalledWith("a");
    expect(screen.queryByText("iPhone · iOS 18")).toBeNull();
    await waitFor(() => expect(document.activeElement)
      .toBe(screen.getByRole("button", { name: "Revoke iPad · iPadOS 18" })));
  });

  it("says a phone was already removed, and drops only that row when no list came back", async () => {
    const fake = await renderPhonePanel({ devices: TWO });
    fake.phone.revokeDevice.mockResolvedValue({ outcome: "alreadyGone", devices: null });
    fireEvent.click(screen.getByRole("button", { name: "Revoke iPad · iPadOS 18" }));
    fireEvent.click(screen.getByRole("button", { name: "Revoke iPad · iPadOS 18" }));
    expect((await screen.findAllByText("This phone was already removed.")).length).toBeGreaterThan(0);
    expect(screen.getByText("iPhone · iOS 18")).toBeTruthy();
    expect(screen.queryByText("iPad · iPadOS 18")).toBeNull();
  });

  it("keeps the row when a revoke fails, with Retry and Keep", async () => {
    const fake = await renderPhonePanel({ devices: TWO });
    fake.phone.revokeDevice.mockRejectedValueOnce(new PhoneAccessFailure("timedOut"));
    fireEvent.click(screen.getByRole("button", { name: "Revoke iPhone · iOS 18" }));
    fireEvent.click(screen.getByRole("button", { name: "Revoke iPhone · iOS 18" }));
    expect(await screen.findByText(/Could not revoke this phone\. The T3 program did not answer in time/)).toBeTruthy();
    expect(screen.getByText("iPhone · iOS 18")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(fake.phone.revokeDevice).toHaveBeenCalledTimes(2));
  });

  it("says when the list could not be read, with Retry", async () => {
    const fake = await renderPhonePanel({ devices: null, devicesError: "timedOut" });
    expect(screen.getByText("Paired phones could not be read.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(fake.phone.read).toHaveBeenCalledTimes(2));
  });

  it("shows the empty line and the T3 Connect footnote with the pinned command", async () => {
    await renderPhonePanel({ devices: [] });
    expect(screen.getByText("No phones paired yet. Pairing codes appear above.")).toBeTruthy();
    expect(screen.getByText(/auth connect-device --base-dir/)).toBeTruthy();
  });

  it("says paired phones need the chat host while it is not Ready", async () => {
    await renderPhonePanel({ devices: null }, hostStatus("starting"));
    expect(screen.getByText("Pairing and paired phones appear when the chat host is running.")).toBeTruthy();
    expect(screen.queryByRole("list", { name: "Paired phones" })).toBeNull();
  });
});
