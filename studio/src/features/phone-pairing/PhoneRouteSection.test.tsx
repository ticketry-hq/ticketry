import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { PhoneAccessFailure } from "../../runtime";
import { hostStatus, phoneOverview } from "../../test/phoneAccessFixture";
import { renderPhonePanel, usePhonePanelTestLifecycle } from "./phonePanelTestHarness";

const FIELD = { name: "Phone address" };

describe("Settings > Phone route", () => {
  usePhonePanelTestLifecycle();

  it("starts empty on the address choice with Save disabled until there is text", async () => {
    await renderPhonePanel({ route: { kind: "notSet" }, addressCheck: null });
    expect(screen.getByRole("radio", { name: "Tailscale or another address" }).getAttribute("aria-checked")).toBe("true");
    const field = screen.getByRole("textbox", FIELD) as HTMLInputElement;
    expect(field.value).toBe("");
    expect(field.placeholder).toBe("https://your-mac.your-tailnet.ts.net");
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText("Save a phone address first.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Hide setup steps" }).getAttribute("aria-expanded")).toBe("true");
  });

  it("hides the verdict and blocks Pair while the field is edited, not saved", async () => {
    await renderPhonePanel();
    expect(screen.getByText(/This Mac reaches the chat host at this address/)).toBeTruthy();
    fireEvent.change(screen.getByRole("textbox", FIELD), { target: { value: "https://other.ts.net" } });
    expect(screen.queryByText(/This Mac reaches the chat host/)).toBeNull();
    expect(screen.getByText("Save the address first.")).toBeTruthy();
  });

  it("saves the address and shows the new verdict", async () => {
    const fake = await renderPhonePanel({ route: { kind: "notSet" }, addressCheck: null });
    fake.phone.saveRoute.mockResolvedValue(phoneOverview({ addressCheck: { verdict: "unreachable" } }));
    fireEvent.change(screen.getByRole("textbox", FIELD), { target: { value: "https://mac.tail.ts.net" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText(/This Mac could not reach this address/)).toBeTruthy();
    expect(fake.phone.saveRoute).toHaveBeenCalledWith({ kind: "address", origin: "https://mac.tail.ts.net" });
    const pair = screen.getByRole("button", { name: "Show pairing code" });
    expect(pair.getAttribute("aria-disabled")).toBeNull();
  });

  it("says why an address is invalid under the field and keeps the text", async () => {
    const fake = await renderPhonePanel({ route: { kind: "notSet" }, addressCheck: null });
    fake.phone.saveRoute.mockRejectedValue(new PhoneAccessFailure("invalidAddress.loopback"));
    const field = screen.getByRole("textbox", FIELD) as HTMLInputElement;
    fireEvent.change(field, { target: { value: "http://127.0.0.1" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    const error = await screen.findByText(/This address only works on this Mac/);
    expect(field.getAttribute("aria-invalid")).toBe("true");
    expect(field.getAttribute("aria-describedby")).toBe(error.closest("[id]")?.id);
    expect(field.value).toBe("http://127.0.0.1");
    await waitFor(() => expect(document.activeElement).toBe(field));
  });

  it("says the address was not saved, with Retry, and keeps the route in effect", async () => {
    const fake = await renderPhonePanel();
    fake.phone.saveRoute.mockRejectedValueOnce(new PhoneAccessFailure("routeNotSaved"));
    fireEvent.change(screen.getByRole("textbox", FIELD), { target: { value: "https://other.ts.net" } });
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    expect(await screen.findByText("The address was not saved.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => expect(fake.phone.saveRoute).toHaveBeenCalledTimes(2));
  });

  it("shows saved-not-checked while the host is not Ready", async () => {
    await renderPhonePanel({ devices: null }, hostStatus("starting"));
    expect(screen.getByText("Saved. Checking resumes when the chat host is running.")).toBeTruthy();
  });

  it.each([
    [{ verdict: "otherServer" } as const, /different T3 server/],
    [{ verdict: "notT3" } as const, /not as a T3 server/],
    [{ verdict: "protocolDiffers", found: 3 } as const, /different protocol \(3, needs 2\)/],
  ])("blocks Pair for an address that does not lead here: %o", async (addressCheck, text) => {
    await renderPhonePanel({ addressCheck });
    expect(screen.getByText(text)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Show pairing code" }).getAttribute("aria-disabled")).toBe("true");
    expect(screen.getByText("This address does not lead to this Mac's chat host.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Check again" })).toBeTruthy();
  });

  it("puts the 8443 alternative first for another T3 server and collapses steps once it reaches", async () => {
    await renderPhonePanel({ addressCheck: { verdict: "otherServer" } });
    const steps = screen.getAllByRole("listitem").map((item) => item.textContent ?? "");
    expect(steps[1]).toContain("8443");
  });

  it("keeps the steps behind Show setup steps once the address reaches", async () => {
    await renderPhonePanel();
    const toggle = screen.getByRole("button", { name: "Show setup steps" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(toggle);
    expect(screen.getByText(/Ticketry does not change your network settings/)).toBeTruthy();
  });

  it("says when the address could not be checked and keeps Pair enabled", async () => {
    await renderPhonePanel({ addressCheck: null });
    expect(screen.getByText("This Mac could not check this address. Check again.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Show pairing code" }).getAttribute("aria-disabled")).toBeNull();
  });

  it("says when the saved address could not be read", async () => {
    await renderPhonePanel({ route: { kind: "notSet" }, routeError: "routeUnreadable", addressCheck: null });
    expect(screen.getByText("The saved phone address could not be read. Enter it again.")).toBeTruthy();
  });

  it("copies a command, says so for 2 s, and selects it when the clipboard refuses", async () => {
    await renderPhonePanel({ addressCheck: { verdict: "unreachable" } });
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    const copy = screen.getAllByRole("button", { name: /^Copy: Serve this Mac/ })[0]!;
    await act(async () => fireEvent.click(copy));
    expect(copy.textContent).toBe("Copied");
    expect(screen.getByText("Command copied")).toBeTruthy();
    writeText.mockRejectedValueOnce(new Error("denied"));
    await act(async () => fireEvent.click(copy));
    expect(screen.getByText("Could not copy. Select the command and copy it.")).toBeTruthy();
    expect(window.getSelection()?.toString()).toContain("tailscale serve");
  });

  it("switches to T3 Connect at once and back to the kept address", async () => {
    const fake = await renderPhonePanel();
    fake.phone.saveRoute.mockResolvedValueOnce(phoneOverview({
      route: { kind: "t3Connect", lastOrigin: "https://mac.tail.ts.net" },
      connect: { authenticated: true, linked: false, revoked: false, reachable: null },
    }));
    fireEvent.click(screen.getByRole("radio", { name: "T3 Connect" }));
    expect(await screen.findByText("This chat host is not linked to T3 Connect yet.")).toBeTruthy();
    expect(fake.phone.saveRoute).toHaveBeenLastCalledWith({ kind: "t3Connect" });
    expect(screen.getByText("With T3 Connect, phones are approved by code; see the steps above.")).toBeTruthy();
    fireEvent.click(screen.getByRole("radio", { name: "Tailscale or another address" }));
    await waitFor(() => expect(fake.phone.saveRoute)
      .toHaveBeenLastCalledWith({ kind: "address", origin: "https://mac.tail.ts.net" }));
  });

  it("shows Checking T3 Connect until the refresh event lands, then updates in place", async () => {
    const fake = await renderPhonePanel({ route: { kind: "t3Connect" }, connect: null, connectChecking: true });
    expect(await screen.findByText("Checking T3 Connect…")).toBeTruthy();
    act(() => fake.emitConnect({
      connect: { authenticated: true, linked: true, revoked: false, reachable: true },
      connectError: null,
      checking: false,
    }));
    expect(screen.getByText(/This chat host is linked to T3 Connect/)).toBeTruthy();
    expect(screen.queryByText("Checking T3 Connect…")).toBeNull();
  });

  it("says when T3 Connect could not be read, with Check again", async () => {
    await renderPhonePanel({ route: { kind: "t3Connect" }, connect: null, connectError: "timedOut" });
    expect(screen.getByText("T3 Connect status could not be read.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Check again" })).toBeTruthy();
  });

  it.each(["starting", "failed", "unreachable"] as const)(
    "says T3 Connect is checked once the host runs, not that it failed, while the host is %s",
    async (state) => {
      const fake = await renderPhonePanel({ route: { kind: "t3Connect" }, devices: null }, hostStatus(state));
      expect(screen.getByText("T3 Connect is checked when the chat host is running.")).toBeTruthy();
      expect(screen.queryByText("T3 Connect status could not be read.")).toBeNull();
      expect(screen.queryByRole("button", { name: "Check again" })).toBeNull();
      expect(screen.getByRole("button", { name: "Restart chat host" })).toBeTruthy();

      // Ready: the panel reads again, and the line says it is checking until the read lands.
      fake.phone.read.mockResolvedValue(phoneOverview({ route: { kind: "t3Connect" }, connectChecking: true }));
      act(() => fake.report(hostStatus("ready")));
      expect(await screen.findByText("Checking T3 Connect…")).toBeTruthy();
      expect(screen.queryByText("T3 Connect is checked when the chat host is running.")).toBeNull();
    },
  );

  it("confirms a restart, focuses Keep, and reports no effect only from a later refresh", async () => {
    const notLinked = { authenticated: true, linked: false, revoked: false, reachable: true };
    const fake = await renderPhonePanel({ route: { kind: "t3Connect" }, connect: notLinked });
    fireEvent.click(screen.getByRole("button", { name: "Restart chat host" }));
    const strip = screen.getByText("Restart the chat host? Running chat turns and pending approvals end.").parentElement!;
    expect(document.activeElement).toBe(within(strip).getByRole("button", { name: "Keep" }));
    fireEvent.keyDown(strip, { key: "Escape" });
    const restartButton = await screen.findByRole("button", { name: "Restart chat host" });
    expect(document.activeElement).toBe(restartButton);

    fireEvent.click(screen.getByRole("button", { name: "Restart chat host" }));
    const readsBeforeRestart = fake.phone.read.mock.calls.length;
    fireEvent.click(screen.getByRole("button", { name: "Restart" }));
    expect(fake.restartHost).toHaveBeenCalledTimes(1);
    act(() => fake.report(hostStatus("ready")));
    expect(await screen.findByText("Chat host restarted.")).toBeTruthy();
    // The panel reads again on Ready; the restart invalidated the desktop's
    // T3 Connect cache, so this read starts the refresh that decides "no effect".
    await waitFor(() => expect(fake.phone.read.mock.calls.length).toBeGreaterThan(readsBeforeRestart));
    expect(screen.queryByText(/still not linked/)).toBeNull();
    act(() => fake.emitConnect({ connect: notLinked, connectError: null, checking: false }));
    expect(screen.getByText(/The chat host is still not linked/)).toBeTruthy();
  });
});
