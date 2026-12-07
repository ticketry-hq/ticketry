import { beforeEach, describe, expect, it, vi } from "vitest";
import { endAgentRun } from "./agentRunActions";

const fake = vi.hoisted(() => ({
  host: "t3_thread" as string | undefined,
  end: vi.fn(async (_runId: string) => {}),
}));

vi.mock("../status", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../status")>()),
  readAgentRun: () => (fake.host ? { host: fake.host } : null),
}));

vi.mock("../terminal", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../terminal")>()),
  endChatConversation: fake.end,
}));

describe("endAgentRun", () => {
  beforeEach(() => {
    fake.end.mockClear();
    fake.host = "t3_thread";
  });

  it("ends a chat run through update_agent_run{end}", async () => {
    expect(await endAgentRun("chat-run-1")).toBe(true);
    expect(fake.end).toHaveBeenCalledWith("chat-run-1");
  });

  it("declines a terminal run: closing its terminal ends it", async () => {
    fake.host = "terminal";
    expect(await endAgentRun("run-1")).toBe(false);
    expect(fake.end).not.toHaveBeenCalled();
  });

  it("uses the host the caller names when the run is not held", async () => {
    fake.host = undefined;
    expect(await endAgentRun("chat-run-1")).toBe(false);
    expect(await endAgentRun("chat-run-1", "t3_thread")).toBe(true);
    expect(fake.end).toHaveBeenCalledTimes(1);
  });
});
