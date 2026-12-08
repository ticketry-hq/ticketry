import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { PhoneAccessFailure } from "../../runtime";
import { phoneDevice, phoneOverview, TEST_QR } from "../../test/phoneAccessFixture";
import { renderPhonePanel, usePhonePanelTestLifecycle } from "./phonePanelTestHarness";
import { PAIRING_CHECK_INTERVAL_MS } from "./usePhonePairingCode";

const SHOW = { name: "Show pairing code" };
const QR = { name: "Pairing code for the T3 app. It works once and expires in 5 minutes." };

async function showCode() {
  fireEvent.click(screen.getByRole("button", SHOW));
  return screen.findByRole("img", QR);
}

describe("Settings > Phone: Pair a phone", () => {
  usePhonePanelTestLifecycle();

  it("shows the QR on a white tile with the scan line, countdown and Cancel code focused", async () => {
    await renderPhonePanel();
    expect(screen.getByText("Works once, for 5 minutes, with the T3 app.")).toBeTruthy();
    const qr = await showCode();
    expect(qr.getAttribute("src")).toBe(TEST_QR);
    expect(qr.getAttribute("width")).toBe("240");
    expect(qr.parentElement?.className).toContain("bg-white");
    expect(qr.parentElement?.className).toContain("p-4");
    expect(screen.getByText("Scan this with the T3 app on your phone: add a connection, then scan.")).toBeTruthy();
    expect(screen.getByText(/Expires in [45]:\d\d/)).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Cancel code" }));
  });

  it("never puts the pairing link anywhere on the page but the QR image", async () => {
    const fake = await renderPhonePanel();
    fake.phone.createPairing.mockResolvedValue({
      id: "pair-secret-id",
      expiresAt: new Date(Date.now() + 300_000).toISOString(),
      qrImage: TEST_QR,
    });
    await showCode();
    const html = document.body.innerHTML;
    expect(html).not.toContain("pair-secret-id");
    expect(html).not.toMatch(/#token|pairingToken/);
    expect(screen.queryByRole("button", { name: /copy link/i })).toBeNull();
  });

  it("returns to Show pairing code, focused, after Cancel code, and withdraws", async () => {
    const fake = await renderPhonePanel();
    await showCode();
    fireEvent.click(screen.getByRole("button", { name: "Cancel code" }));
    expect(screen.queryByRole("img")).toBeNull();
    expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("pair-1");
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("button", SHOW)));
  });

  it("reads Phone paired, focuses it and highlights the new row", async () => {
    const fake = await renderPhonePanel({ devices: [phoneDevice("old")] });
    fake.phone.checkPairing.mockResolvedValue({ state: "paired", devices: [phoneDevice("old"), phoneDevice("new", { deviceType: "iPad" })] });
    await showCode();
    await waitFor(() => expect(screen.getByText("Phone paired.")).toBeTruthy(), { timeout: PAIRING_CHECK_INTERVAL_MS + 2000 });
    expect(screen.queryByRole("img")).toBeNull();
    const row = screen.getByText("iPad · iOS 18").closest("li");
    expect(row?.className).toContain("bg-lifecycle-success/10");
    expect(document.activeElement?.textContent).toContain("Phone paired.");
  }, 10_000);

  it("says the code was cancelled outside Ticketry", async () => {
    const fake = await renderPhonePanel();
    fake.phone.checkPairing.mockResolvedValue({ state: "withdrawn" });
    await showCode();
    await waitFor(() => expect(screen.getByText("This code was cancelled outside Ticketry.")).toBeTruthy(), { timeout: PAIRING_CHECK_INTERVAL_MS + 2000 });
  }, 10_000);

  it("says it could not confirm when the final check fails, and reads the phones again", async () => {
    const fake = await renderPhonePanel();
    fake.phone.createPairing.mockResolvedValue({
      id: "pair-1",
      expiresAt: new Date(Date.now() + 1000).toISOString(),
      qrImage: TEST_QR,
    });
    fake.phone.checkPairing.mockRejectedValue(new PhoneAccessFailure("timedOut"));
    await showCode();
    const readsBefore = fake.phone.read.mock.calls.length;
    expect(await screen.findByText(/could not confirm whether a phone paired/, {}, { timeout: 4000 })).toBeTruthy();
    expect(screen.queryByRole("img")).toBeNull();
    expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("pair-1");
    await waitFor(() => expect(fake.phone.read.mock.calls.length).toBeGreaterThan(readsBefore));
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Show a new code" }));
  }, 10_000);

  it("shows a failed create with its sentence and Try again", async () => {
    const fake = await renderPhonePanel();
    fake.phone.createPairing.mockRejectedValueOnce(new PhoneAccessFailure("timedOut"));
    fireEvent.click(screen.getByRole("button", SHOW));
    expect(await screen.findByText("The T3 program did not answer in time. Try again.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("reads the overview again when the desktop says the address is no longer usable", async () => {
    const fake = await renderPhonePanel();
    fake.phone.createPairing.mockRejectedValueOnce(new PhoneAccessFailure("addressNotUsable"));
    fake.phone.read.mockResolvedValue(phoneOverview({ addressCheck: { verdict: "notT3" } }));
    fireEvent.click(screen.getByRole("button", SHOW));
    expect(await screen.findByText("This address answers, but not as a T3 server.")).toBeTruthy();
    expect(screen.getByRole("button", SHOW).getAttribute("aria-disabled")).toBe("true");
  });

  it("keeps a disabled Pair focusable with its reason beside it", async () => {
    const fake = await renderPhonePanel({ addressCheck: { verdict: "otherServer" } });
    const pair = screen.getByRole("button", SHOW) as HTMLButtonElement;
    expect(pair.disabled).toBe(false);
    expect(pair.getAttribute("aria-disabled")).toBe("true");
    const reason = document.getElementById(pair.getAttribute("aria-describedby") ?? "");
    expect(reason?.textContent).toBe("This address does not lead to this Mac's chat host.");
    act(() => pair.click());
    expect(fake.phone.createPairing).not.toHaveBeenCalled();
  });

  it("withdraws a shown code when the route is saved", async () => {
    const fake = await renderPhonePanel();
    await showCode();
    fireEvent.click(screen.getByRole("radio", { name: "T3 Connect" }));
    await waitFor(() => expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("pair-1"));
    expect(screen.queryByRole("img")).toBeNull();
  });

  it("states the phone app's protocol and what a mismatch message means", async () => {
    await renderPhonePanel();
    expect(screen.getByText(/Needs a T3 app that speaks protocol 2, checked for T3 server 0\.1\.14\./)).toBeTruthy();
  });
});
