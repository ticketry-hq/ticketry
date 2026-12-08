import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PhoneAccessFailure, type PhonePairingCheck } from "../../runtime";
import { installPhoneRuntime, phoneDevice, uninstallPhoneRuntime, type FakePhoneHost } from "../../test/phoneAccessFixture";
import {
  PAIRING_CHECK_INTERVAL_MS,
  PAIRING_CHECK_LIMIT,
  usePhonePairingCode,
} from "./usePhonePairingCode";

const START = new Date("2026-12-08T09:00:00Z");
const EXPIRES = new Date(START.getTime() + 300_000).toISOString();

let fake: FakePhoneHost;
const onPaired = vi.fn();
const onExpired = vi.fn();
const onUnconfirmed = vi.fn();
const onAddressNotUsable = vi.fn();

function setVisible(visible: boolean): void {
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => (visible ? "visible" : "hidden") });
  document.dispatchEvent(new Event("visibilitychange"));
}

function renderCode(routeRevision = 0) {
  return renderHook(
    ({ revision }) => usePhonePairingCode({
      runtime: fake.phone, routeRevision: revision, onPaired, onExpired, onUnconfirmed, onAddressNotUsable,
    }),
    { initialProps: { revision: routeRevision } },
  );
}

async function flush(): Promise<void> {
  await act(async () => {});
}

async function show(hook: ReturnType<typeof renderCode>): Promise<void> {
  act(() => hook.result.current.create());
  await flush();
}

async function tick(ms: number): Promise<void> {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms);
  });
}

describe("usePhonePairingCode", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(START);
    vi.clearAllMocks();
    fake = installPhoneRuntime();
    fake.phone.createPairing.mockResolvedValue({ id: "pair-1", expiresAt: EXPIRES, qrImage: "data:image/svg+xml;base64,AA" });
    setVisible(true);
  });

  afterEach(() => {
    uninstallPhoneRuntime();
    vi.useRealTimers();
  });

  it("checks 4 s after the previous check settles, never overlapping a slow one", async () => {
    let settle: ((value: PhonePairingCheck) => void) | null = null;
    fake.phone.checkPairing.mockImplementation(() => new Promise((done) => { settle = done; }));
    const hook = renderCode();
    await show(hook);
    expect(hook.result.current.phase.kind).toBe("shown");
    await tick(PAIRING_CHECK_INTERVAL_MS);
    expect(fake.phone.checkPairing).toHaveBeenCalledTimes(1);
    await tick(PAIRING_CHECK_INTERVAL_MS * 3);
    expect(fake.phone.checkPairing).toHaveBeenCalledTimes(1);
    await act(async () => settle?.({ state: "open" }));
    await tick(PAIRING_CHECK_INTERVAL_MS - 1);
    expect(fake.phone.checkPairing).toHaveBeenCalledTimes(1);
    await tick(1);
    expect(fake.phone.checkPairing).toHaveBeenCalledTimes(2);
  });

  it("says it cannot confirm after three failed checks, and stops saying so after a good one", async () => {
    fake.phone.checkPairing.mockRejectedValue(new PhoneAccessFailure("timedOut"));
    const hook = renderCode();
    await show(hook);
    await tick(PAIRING_CHECK_INTERVAL_MS * 2);
    expect(hook.result.current.phase).toMatchObject({ kind: "shown", cannotConfirm: false });
    await tick(PAIRING_CHECK_INTERVAL_MS);
    expect(hook.result.current.phase).toMatchObject({ kind: "shown", cannotConfirm: true });
    fake.phone.checkPairing.mockResolvedValue({ state: "open" });
    await tick(PAIRING_CHECK_INTERVAL_MS);
    expect(hook.result.current.phase).toMatchObject({ kind: "shown", cannotConfirm: false });
  });

  it("stops at 80 checks, failures included", async () => {
    vi.setSystemTime(START);
    fake.phone.createPairing.mockResolvedValue({
      id: "pair-1", expiresAt: new Date(START.getTime() + 3_600_000).toISOString(), qrImage: "data:image/svg+xml;base64,AA",
    });
    fake.phone.checkPairing.mockRejectedValue(new PhoneAccessFailure("failed"));
    const hook = renderCode();
    await show(hook);
    await tick(PAIRING_CHECK_INTERVAL_MS * (PAIRING_CHECK_LIMIT + 10));
    expect(fake.phone.checkPairing).toHaveBeenCalledTimes(PAIRING_CHECK_LIMIT);
  });

  it("pauses while hidden and checks once on return", async () => {
    const hook = renderCode();
    await show(hook);
    act(() => setVisible(false));
    await tick(PAIRING_CHECK_INTERVAL_MS * 5);
    expect(fake.phone.checkPairing).not.toHaveBeenCalled();
    act(() => setVisible(true));
    await flush();
    expect(fake.phone.checkPairing).toHaveBeenCalledTimes(1);
  });

  it("reports a phone that paired in the last seconds as paired at expiry", async () => {
    fake.phone.checkPairing.mockImplementation(async () => (Date.now() >= START.getTime() + 300_000
      ? { state: "paired", devices: [phoneDevice("new")] }
      : { state: "open" }));
    const hook = renderCode();
    await show(hook);
    await tick(300_000 + 1000);
    expect(hook.result.current.phase.kind).toBe("paired");
    expect(onPaired).toHaveBeenCalledWith([phoneDevice("new")]);
  });

  it("reports paired when the page returns after expiry and the phone paired meanwhile", async () => {
    const hook = renderCode();
    await show(hook);
    act(() => setVisible(false));
    await tick(400_000);
    fake.phone.checkPairing.mockResolvedValue({ state: "paired", devices: [phoneDevice("new")] });
    act(() => setVisible(true));
    await flush();
    expect(hook.result.current.phase.kind).toBe("paired");
  });

  it("clears the image at expiry and hands the final list on", async () => {
    fake.phone.checkPairing.mockImplementation(async () => (Date.now() >= START.getTime() + 300_000
      ? { state: "expired", devices: [phoneDevice("old")] }
      : { state: "open" }));
    const hook = renderCode();
    await show(hook);
    await tick(301_000);
    expect(hook.result.current.phase).toEqual({ kind: "expired" });
    expect(onExpired).toHaveBeenCalledWith([phoneDevice("old")]);
  });

  it("withdraws the link and reads the phones again when the final check fails", async () => {
    fake.phone.checkPairing.mockImplementation(async () => {
      if (Date.now() >= START.getTime() + 300_000) throw new PhoneAccessFailure("timedOut");
      return { state: "open" };
    });
    const hook = renderCode();
    await show(hook);
    await tick(301_000);
    expect(hook.result.current.phase).toEqual({ kind: "expired", unconfirmed: true });
    expect(onUnconfirmed).toHaveBeenCalledTimes(1);
    expect(onExpired).not.toHaveBeenCalled();
    expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("pair-1");
  });

  it("withdraws a link still open at its final check", async () => {
    fake.phone.checkPairing.mockResolvedValue({ state: "open" });
    const hook = renderCode();
    await show(hook);
    await tick(301_000);
    expect(hook.result.current.phase).toEqual({ kind: "expired" });
    expect(fake.phone.withdrawPairing).toHaveBeenCalledTimes(1);
    expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("pair-1");
    expect(onUnconfirmed).not.toHaveBeenCalled();
  });

  it("reads a link gone at the final check as expired, not cancelled elsewhere", async () => {
    fake.phone.checkPairing.mockImplementation(async () => (Date.now() >= START.getTime() + 300_000
      ? { state: "withdrawn" }
      : { state: "open" }));
    const hook = renderCode();
    await show(hook);
    await tick(301_000);
    expect(hook.result.current.phase).toEqual({ kind: "expired" });
    expect(fake.phone.withdrawPairing).not.toHaveBeenCalled();
  });

  it("announces only at whole minutes", async () => {
    const hook = renderCode();
    await show(hook);
    expect(hook.result.current.announcement).toMatch(/Pairing code shown/);
    await tick(59_000);
    expect(hook.result.current.announcement).toMatch(/Pairing code shown/);
    await tick(2_000);
    expect(hook.result.current.announcement).toBe("4 minutes left");
  });

  it("withdraws once on unmount, Cancel and a route change", async () => {
    const hook = renderCode();
    await show(hook);
    hook.unmount();
    expect(fake.phone.withdrawPairing).toHaveBeenCalledTimes(1);
    expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("pair-1");

    const second = renderCode();
    await show(second);
    act(() => second.result.current.cancel());
    expect(second.result.current.phase).toEqual({ kind: "idle", exit: "cancelled" });
    expect(fake.phone.withdrawPairing).toHaveBeenCalledTimes(2);

    await show(second);
    second.rerender({ revision: 1 });
    expect(second.result.current.phase).toEqual({ kind: "idle", exit: "routeChanged" });
    expect(fake.phone.withdrawPairing).toHaveBeenCalledTimes(3);
    second.unmount();
    expect(fake.phone.withdrawPairing).toHaveBeenCalledTimes(3);
  });

  it("withdraws a code that arrives after unmount without showing it", async () => {
    let answer: ((value: { id: string; expiresAt: string; qrImage: string }) => void) | null = null;
    fake.phone.createPairing.mockImplementation(() => new Promise((done) => { answer = done; }));
    const hook = renderCode();
    act(() => hook.result.current.create());
    hook.unmount();
    await act(async () => answer?.({ id: "late", expiresAt: EXPIRES, qrImage: "data:image/svg+xml;base64,AA" }));
    expect(fake.phone.withdrawPairing).toHaveBeenCalledWith("late");
  });

  it("reads a withdrawn code, a cancelled create and an unusable address", async () => {
    fake.phone.checkPairing.mockResolvedValue({ state: "withdrawn" });
    const hook = renderCode();
    await show(hook);
    await tick(PAIRING_CHECK_INTERVAL_MS);
    expect(hook.result.current.phase).toEqual({ kind: "withdrawnElsewhere" });

    fake.phone.createPairing.mockRejectedValueOnce(new PhoneAccessFailure("pairingCancelled"));
    await show(hook);
    expect(hook.result.current.phase).toEqual({ kind: "idle", exit: null });

    fake.phone.createPairing.mockRejectedValueOnce(new PhoneAccessFailure("addressNotUsable"));
    await show(hook);
    expect(hook.result.current.phase).toEqual({ kind: "idle", exit: "addressNotUsable" });
    expect(onAddressNotUsable).toHaveBeenCalledTimes(1);

    fake.phone.createPairing.mockRejectedValueOnce(new PhoneAccessFailure("timedOut"));
    await show(hook);
    expect(hook.result.current.phase).toEqual({ kind: "failed", code: "timedOut" });
  });
});
