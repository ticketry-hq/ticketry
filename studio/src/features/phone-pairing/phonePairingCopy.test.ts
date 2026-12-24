import { describe, expect, it } from "vitest";
import {
  KNOWN_FAILURE_CODES,
  addressVerdictCopy,
  invalidAddressCopy,
  noChatHostCopy,
  phoneFailureCopy,
  PHONE_COPY,
} from "./phonePairingCopy";
import { expiresInCopy, minutesLeftCopy } from "../../shared/utilities/codeCountdown";
import { pairedPhoneDates, pairedPhoneName } from "./pairedPhoneText";

function sentences(value: unknown): string[] {
  if (typeof value === "string") return [value];
  if (value && typeof value === "object") return Object.values(value).flatMap(sentences);
  return [];
}

describe("phone pairing copy", () => {
  it("gives every wire code, dotted reason and verdict a sentence", () => {
    for (const code of KNOWN_FAILURE_CODES) expect(phoneFailureCopy(code)).not.toMatch(/Something went wrong/);
    for (const why of ["empty", "scheme", "host", "loopback", "path"]) {
      expect(phoneFailureCopy(`invalidAddress.${why}`)).toBe(invalidAddressCopy(why));
    }
    for (const reason of ["needsMacOS14", "configInvalid", "dataDirNotOwned", "stopping", "attached"]) {
      expect(noChatHostCopy(reason)).toBeTruthy();
    }
    expect(noChatHostCopy("notConfigured")).toBeNull();
    expect(phoneFailureCopy("unreadable.overview")).toBe(phoneFailureCopy("unreadable"));
    expect(phoneFailureCopy("mystery")).toBe("Something went wrong (mystery). Try again.");
    for (const verdict of ["reaches", "otherServer", "notT3", "unreachable"] as const) {
      expect(addressVerdictCopy({ verdict }, 2)).toMatch(/\.$/);
    }
    expect(addressVerdictCopy({ verdict: "protocolDiffers", found: 3 }, 2)).toContain("(3, needs 2)");
  });

  it("states what this Mac checked, never that the phone can connect", () => {
    expect(addressVerdictCopy({ verdict: "reaches" }, 2)).toBe("This Mac reaches the chat host at this address.");
    expect(addressVerdictCopy({ verdict: "unreachable" }, 2)).toContain("Phones on your tailnet may still connect");
  });

  it("carries no link, token or exclamation mark in any sentence", () => {
    for (const sentence of sentences(PHONE_COPY)) {
      expect(sentence).not.toMatch(/#|token|!/i);
    }
  });

  it("counts down in m:ss and announces whole minutes", () => {
    expect(expiresInCopy(299)).toBe("Expires in 4:59");
    expect(expiresInCopy(5)).toBe("Expires in 0:05");
    expect(minutesLeftCopy(1)).toBe("1 minute left");
    expect(minutesLeftCopy(4)).toBe("4 minutes left");
  });

  it("writes a paired phone's row text", () => {
    const now = new Date("2026-12-08T11:00:00Z");
    const device = {
      sessionId: "s", deviceType: null, os: "iOS 18", browser: "Safari",
      issuedAt: "2026-12-08T09:00:00Z", lastConnectedAt: "2026-12-08T09:00:00Z", expiresAt: null,
    };
    expect(pairedPhoneName(device)).toBe("Phone · iOS 18 · Safari");
    expect(pairedPhoneDates(device, now)).toBe("Paired 8 Dec · Last connected 2 hours ago");
    expect(pairedPhoneDates({ ...device, lastConnectedAt: null }, now)).toBe("Paired 8 Dec · Last connected Never");
  });
});
