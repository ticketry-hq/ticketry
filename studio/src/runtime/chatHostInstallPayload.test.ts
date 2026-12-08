import { afterEach, describe, expect, it, vi } from "vitest";
import {
  parseChatHostInstallAnswer,
  parseChatHostInstallStatus,
} from "./chatHostInstallPayload";

// The pin's envelope, as install_status.rs serialises it on every status.
const pin = { version: "0.1.14", archiveBytes: 150171916 };

// Mirrors install_status.rs's every_status_serialises_with_its_tag_and_the_pin.
const WIRE: ReadonlyArray<Record<string, unknown>> = [
  { state: "unsupported" },
  { state: "external" },
  { state: "attached" },
  { state: "notOwned" },
  { state: "checking" },
  { state: "notInstalled", partialBytes: 7, complete: false },
  { state: "updateNeeded", installedVersion: "0.1.13", partialBytes: 0 },
  { state: "downloading", received: 1, total: 2, attempt: 1 },
  { state: "retrying", inSeconds: 4, attempt: 2, reason: "connect" },
  { state: "verifying" },
  { state: "unpacking", files: 3, totalFiles: 9 },
  { state: "installed" },
  { state: "damaged" },
  { state: "failed", reason: "diskFull", partialBytes: 5, needed: 10, available: 3 },
];

afterEach(() => vi.restoreAllMocks());

describe("chat host install status payload", () => {
  it("reads every state the desktop sends, with the pin", () => {
    for (const wire of WIRE) {
      expect(parseChatHostInstallStatus({ ...wire, ...pin })).toEqual({ ...wire, ...pin });
    }
  });

  it("reads a failure without disk figures as null figures", () => {
    expect(parseChatHostInstallStatus({ state: "failed", reason: "checksumMismatch", partialBytes: 0, ...pin }))
      .toEqual({ state: "failed", reason: "checksumMismatch", partialBytes: 0, needed: null, available: null, ...pin });
  });

  it("reads every failure reason", () => {
    for (const reason of [
      "offline", "network", "releaseMissing", "insecureRedirect", "sizeMismatch", "checksumMismatch",
      "extractRefused", "treeMismatch", "diskFull", "writeFailed", "wrongFile",
    ]) {
      expect(parseChatHostInstallStatus({ state: "failed", reason, partialBytes: 0, ...pin }))
        .toMatchObject({ state: "failed", reason });
    }
  });

  it("tolerates a missing pin: a build without chat sends a bare unsupported", () => {
    expect(parseChatHostInstallStatus({ state: "unsupported" }))
      .toEqual({ state: "unsupported", version: null, archiveBytes: null });
  });

  it("reads an unknown state, reason or malformed field as checking and logs it once", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const unknown = { state: "teleporting", ...pin };
    expect(parseChatHostInstallStatus(unknown)).toEqual({ state: "checking", ...pin });
    expect(parseChatHostInstallStatus(unknown)).toEqual({ state: "checking", ...pin });
    expect(warn).toHaveBeenCalledTimes(1);
    expect(parseChatHostInstallStatus({ state: "failed", reason: "gremlins", partialBytes: 0 }).state).toBe("checking");
    expect(parseChatHostInstallStatus({ state: "downloading", received: -1, total: 2, attempt: 1 }).state).toBe("checking");
    expect(parseChatHostInstallStatus({ state: "retrying", inSeconds: 1, attempt: 1, reason: "later" }).state).toBe("checking");
    expect(parseChatHostInstallStatus(null).state).toBe("checking");
    expect(parseChatHostInstallStatus([]).state).toBe("checking");
  });
});

describe("chat host install command answer", () => {
  it("reads each refusal", () => {
    for (const refusal of ["unsupported", "external", "attachedServer", "notOwned", "busy"]) {
      expect(parseChatHostInstallAnswer({ refused: refusal })).toEqual({ kind: "refused", refusal });
    }
  });

  it("reads an unknown refusal as busy, logged", () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    expect(parseChatHostInstallAnswer({ refused: "sleepy" })).toEqual({ kind: "refused", refusal: "busy" });
    expect(warn).toHaveBeenCalled();
  });

  it("reads a status answer (install_commands_tests.rs's wire snapshot)", () => {
    expect(parseChatHostInstallAnswer({ state: "notInstalled", partialBytes: 0, complete: false, ...pin })).toEqual({
      kind: "status",
      status: { state: "notInstalled", partialBytes: 0, complete: false, ...pin },
    });
  });
});
