import { describe, expect, it } from "vitest";
import { parseChatHostStatus } from "./chatHostStatusPayload";

describe("chat host status payload", () => {
  it("keeps the facts that belong to each state", () => {
    expect(parseChatHostStatus({ state: "ready", reason: null, found: null, expected: null }))
      .toEqual({ state: "ready", reason: null, found: null, expected: null });
    expect(parseChatHostStatus({ state: "failed", reason: "gaveUp", found: "x", expected: null }))
      .toEqual({ state: "failed", reason: "gaveUp", found: null, expected: null });
    expect(parseChatHostStatus({ state: "versionMismatch", reason: "x", found: "1.0", expected: "1.1" }))
      .toEqual({ state: "versionMismatch", reason: null, found: "1.0", expected: "1.1" });
  });

  it("reads an unknown or malformed status as unreachable", () => {
    expect(parseChatHostStatus({ state: "sleeping" }).state).toBe("unreachable");
    expect(parseChatHostStatus(null).state).toBe("unreachable");
    expect(parseChatHostStatus("ready").state).toBe("unreachable");
  });
});
