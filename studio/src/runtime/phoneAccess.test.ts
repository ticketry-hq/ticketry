import { describe, expect, it, vi } from "vitest";
import {
  PhoneAccessFailure,
  parsePhoneConnectStatusEvent,
  parsePhoneOverview,
  parsePhonePairingCheck,
  parsePhonePairingView,
  parsePhoneRevokeResult,
} from "./phoneAccess";

const WIRE_OVERVIEW = {
  host: { state: "ready", reason: null, found: null, expected: null },
  route: { kind: "t3Connect", lastOrigin: "https://mac.tail.ts.net" },
  routeError: null,
  addressCheck: null,
  connect: { authenticated: true, linked: false, revoked: false, reachable: null },
  connectError: null,
  connectChecking: true,
  devices: [{ sessionId: "s-1", deviceType: "iPhone", os: "iOS 18", browser: null, issuedAt: "2026-12-08T09:00:00Z", lastConnectedAt: null, expiresAt: null }],
  devicesError: null,
  sidecarPort: 47912,
  tailscale: { command: "a", removeCommand: "b", alternateCommand: "c", alternateRemoveCommand: "d" },
  connectGuide: { executable: "/x/t3", t3Home: "/x/home" },
  phoneApp: { protocol: 2, checkedForServer: "0.1.14" },
};

function code(run: () => unknown): string | null {
  try {
    run();
    return null;
  } catch (error) {
    return error instanceof PhoneAccessFailure ? error.code : "not a PhoneAccessFailure";
  }
}

describe("phone access payloads", () => {
  it("reads the overview the desktop sends, lastOrigin and connectChecking included", () => {
    const overview = parsePhoneOverview(WIRE_OVERVIEW);
    expect(overview.route).toEqual({ kind: "t3Connect", lastOrigin: "https://mac.tail.ts.net" });
    expect(overview.connectChecking).toBe(true);
    expect(overview.connect?.linked).toBe(false);
    expect(overview.devices?.[0]?.sessionId).toBe("s-1");
    expect(overview.addressCheck).toBeNull();
  });

  it("reads each route and verdict, protocolDiffers with its found protocol", () => {
    const parse = (route: unknown, addressCheck: unknown) =>
      parsePhoneOverview({ ...WIRE_OVERVIEW, route, addressCheck });
    expect(parse({ kind: "notSet" }, null).route).toEqual({ kind: "notSet" });
    expect(parse({ kind: "t3Connect" }, null).route).toEqual({ kind: "t3Connect" });
    for (const verdict of ["reaches", "otherServer", "notT3", "unreachable"]) {
      expect(parse({ kind: "address", origin: "https://m" }, { verdict }).addressCheck).toEqual({ verdict });
    }
    expect(parse({ kind: "address", origin: "https://m" }, { verdict: "protocolDiffers", found: 3 }).addressCheck)
      .toEqual({ verdict: "protocolDiffers", found: 3 });
  });

  it("refuses malformed payloads with an unreadable code, never a partial value", () => {
    expect(code(() => parsePhoneOverview(null))).toBe("unreadable.overview");
    expect(code(() => parsePhoneOverview({ ...WIRE_OVERVIEW, route: { kind: "elsewhere" } }))).toBe("unreadable.route");
    expect(code(() => parsePhoneOverview({ ...WIRE_OVERVIEW, addressCheck: { verdict: "maybe" } }))).toBe("unreadable.addressCheck");
    expect(code(() => parsePhoneOverview({ ...WIRE_OVERVIEW, devices: {} }))).toBe("unreadable.devices");
  });

  it("accepts only an SVG data URI as the pairing QR", () => {
    const pairing = { id: "p-1", expiresAt: "2026-12-08T09:05:00Z", qrImage: "data:image/svg+xml;base64,AA" };
    expect(parsePhonePairingView(pairing).id).toBe("p-1");
    expect(code(() => parsePhonePairingView({ ...pairing, qrImage: "https://mac/pair#token=secret" })))
      .toBe("unreadable.pairing");
  });

  it("reads pairing checks and revoke results, a revoke's devices nullable", () => {
    expect(parsePhonePairingCheck({ state: "open" })).toEqual({ state: "open" });
    expect(parsePhonePairingCheck({ state: "withdrawn" })).toEqual({ state: "withdrawn" });
    expect(parsePhonePairingCheck({ state: "paired", devices: [] })).toEqual({ state: "paired", devices: [] });
    expect(parsePhoneRevokeResult({ outcome: "alreadyGone", devices: null }))
      .toEqual({ outcome: "alreadyGone", devices: null });
    expect(code(() => parsePhoneRevokeResult({ outcome: "maybe" }))).toBe("unreadable.revoke");
  });

  it("reads the T3 Connect refresh event", () => {
    expect(parsePhoneConnectStatusEvent({ connect: null, connectError: "timedOut", checking: false }))
      .toEqual({ connect: null, connectError: "timedOut", checking: false });
  });
});

describe("phone access logging", () => {
  it("never logs a pairing reply, even one it cannot read", async () => {
    const { desktopPhoneAccess } = await import("./desktopPhoneAccess");
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const leaky = { id: "pair-secret-id", expiresAt: "2026-12-08T10:00:00Z", qrImage: "https://mac.ts.net/pair#token=secret" };
    const phone = desktopPhoneAccess((async () => leaky) as never);
    await expect(phone.createPairing()).rejects.toMatchObject({ code: "unreadable.pairing" });
    const refusing = desktopPhoneAccess((async () => { throw "timedOut"; }) as never);
    await expect(refusing.checkPairing("pair-secret-id")).rejects.toMatchObject({ code: "timedOut" });
    const logged = warn.mock.calls.flat().map(String).join("\n");
    expect(logged).not.toMatch(/secret|token|data:image/);
    warn.mockRestore();
  });
});
