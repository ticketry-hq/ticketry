import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PhoneAccessFailure, type PhoneOverview } from "../../runtime";
import {
  installPhoneRuntime,
  phoneDevice,
  phoneOverview,
  uninstallPhoneRuntime,
} from "../../test/phoneAccessFixture";
import {
  applyConnectStatus,
  listenForConnectStatus,
  loadPhoneAccess,
  phoneAccessStore,
  removeDevice,
  resetPhoneAccessStoreForTests,
  savePhoneRoute,
} from "./phoneAccessStore";

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => { resolve = done; });
  return { promise, resolve };
}

describe("phone access store", () => {
  beforeEach(() => resetPhoneAccessStoreForTests());
  afterEach(() => {
    resetPhoneAccessStoreForTests();
    uninstallPhoneRuntime();
  });

  it("drops a late read answer once a newer one has landed", async () => {
    const slow = deferred<PhoneOverview>();
    const fake = installPhoneRuntime();
    fake.phone.read
      .mockImplementationOnce(() => slow.promise)
      .mockImplementationOnce(async () => phoneOverview({ sidecarPort: 2 }));
    const first = loadPhoneAccess();
    await loadPhoneAccess();
    slow.resolve(phoneOverview({ sidecarPort: 1 }));
    await first;
    expect(phoneAccessStore.getState().overview?.sidecarPort).toBe(2);
  });

  it("keeps a noChatHost refusal as the load error with its code", async () => {
    const fake = installPhoneRuntime();
    fake.phone.read.mockRejectedValueOnce(new PhoneAccessFailure("noChatHost.needsMacOS14"));
    await loadPhoneAccess();
    expect(phoneAccessStore.getState()).toMatchObject({ overview: null, loadError: "noChatHost.needsMacOS14" });
  });

  it("keeps the old route when a save fails and bumps the route revision either way", async () => {
    const fake = installPhoneRuntime();
    await loadPhoneAccess();
    fake.phone.saveRoute.mockRejectedValueOnce(new PhoneAccessFailure("routeNotSaved"));
    await expect(savePhoneRoute({ kind: "address", origin: "https://other" })).resolves.toBe(false);
    expect(phoneAccessStore.getState()).toMatchObject({
      saveError: "routeNotSaved",
      saving: false,
      routeRevision: 1,
    });
    expect(phoneAccessStore.getState().overview?.route).toEqual({ kind: "address", origin: "https://mac.tail.ts.net" });
  });

  it("lets a T3 Connect event sent during a read win over the read's cached status", async () => {
    const slow = deferred<PhoneOverview>();
    const fake = installPhoneRuntime();
    fake.phone.read.mockImplementationOnce(() => slow.promise);
    await listenForConnectStatus();
    const load = loadPhoneAccess();
    fake.emitConnect({ connect: { authenticated: true, linked: true, revoked: false, reachable: true }, connectError: null, checking: false });
    slow.resolve(phoneOverview({ route: { kind: "t3Connect" }, connect: null, connectChecking: true }));
    await load;
    expect(phoneAccessStore.getState().overview).toMatchObject({ connectChecking: false, connect: { linked: true } });
  });

  it("updates T3 Connect in place and removes a revoked phone when no list came back", async () => {
    installPhoneRuntime(phoneOverview({ devices: [phoneDevice("a"), phoneDevice("b")] }));
    await loadPhoneAccess();
    applyConnectStatus({ connect: null, connectError: "timedOut", checking: false });
    expect(phoneAccessStore.getState().overview).toMatchObject({ connectError: "timedOut", connectChecking: false });
    removeDevice("a");
    expect(phoneAccessStore.getState().overview?.devices?.map((device) => device.sessionId)).toEqual(["b"]);
  });

  it("never stores a QR image or pairing id", async () => {
    installPhoneRuntime();
    await loadPhoneAccess();
    expect(JSON.stringify(phoneAccessStore.getState())).not.toMatch(/data:image|pair-1/);
    vi.restoreAllMocks();
  });
});
