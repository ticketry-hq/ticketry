import { describe, expect, it, vi } from "vitest";
import { desktopAgentChat } from "./desktopAgentChat";
import type { DesktopInvoke } from "./desktopRuntime";

function refusing(message: string): DesktopInvoke {
  return vi.fn(async () => { throw message; }) as unknown as DesktopInvoke;
}

describe("desktop chat host Retry", () => {
  it("reads no host, not a failure, when there is none to restart or chat is not built in", async () => {
    await expect(desktopAgentChat(refusing("no supervised chat host is running")).restartHost())
      .resolves.toBe(false);
    await expect(desktopAgentChat(refusing("agent chat is not part of this build")).restartHost())
      .resolves.toBe(false);
  });

  it("passes any other refusal on", async () => {
    await expect(desktopAgentChat(refusing("the chat host is busy")).restartHost())
      .rejects.toBe("the chat host is busy");
  });
});
