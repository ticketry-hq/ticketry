import { afterEach, describe, expect, it, vi } from "vitest";
import { CHAT_NOT_BUILT } from "./desktopAgentChat";
import { desktopChatServer, UNREADABLE_ANSWER } from "./desktopChatServer";
import type { DesktopInvoke } from "./desktopRuntime";

const LINK = "http://127.0.0.1:47341/pair#token=TEST-PLACEHOLDER";
const READY = { state: "ready", reason: null, found: null, expected: null };
const STATE = {
  savedMode: "attached",
  launchMode: "builtIn",
  connection: { serverVersion: "0.1.15", protocol: 3, expiresAt: "2027-01-08T10:00:00Z" },
  hostStatus: READY,
  blocking: { liveRuns: 0, pendingCleanups: 0 },
  overriddenBy: null,
};

function fakeInvoke(answer: (command: string, args?: Record<string, unknown>) => unknown) {
  return vi.fn(async (command: string, args?: Record<string, unknown>) => answer(command, args)) as unknown as
    DesktopInvoke & ReturnType<typeof vi.fn>;
}

afterEach(() => vi.restoreAllMocks());

describe("desktop chat server", () => {
  it("sends each command with its own arguments and reads the state", async () => {
    const invoke = fakeInvoke(() => STATE);
    const server = desktopChatServer(invoke);
    await expect(server.read()).resolves.toEqual(STATE);
    await expect(server.connect(LINK)).resolves.toEqual(STATE);
    await expect(server.setMode("attached")).resolves.toEqual(STATE);
    expect(invoke).toHaveBeenCalledWith("agent_chat_server_read", undefined);
    expect(invoke).toHaveBeenCalledWith("agent_chat_server_connect", { link: LINK });
    expect(invoke).toHaveBeenCalledWith("agent_chat_server_set_mode", { mode: "attached" });
  });

  it("reads both device rows and scopes mutations to the supplied environment", async () => {
    const devices = {
      ...STATE,
      environments: [
        { kind: "builtIn", environmentId: "built-in-id", status: READY, connection: null },
        { kind: "attached", environmentId: "attached-id", status: READY, connection: STATE.connection },
        { kind: "attached", environmentId: "other-attached-id", status: READY, connection: STATE.connection },
      ],
      defaultChatDevice: "attached",
      defaultEnvironmentId: "attached-id",
    };
    const invoke = fakeInvoke((command) => command === "agent_chat_server_disconnect"
      ? { server: devices, removedRunServers: true } : devices);
    const server = desktopChatServer(invoke);
    await expect(server.read()).resolves.toEqual(devices);
    await expect(server.check?.("attached-id")).resolves.toEqual(devices);
    await expect(server.setMode("attached", "attached-id")).resolves.toEqual(devices);
    await expect(server.disconnect("attached-id")).resolves.toMatchObject({ server: devices });
    expect(invoke).toHaveBeenCalledWith("agent_chat_server_check", { environmentId: "attached-id" });
    expect(invoke).toHaveBeenCalledWith("agent_chat_server_set_mode", { mode: "attached", environmentId: "attached-id" });
    expect(invoke).toHaveBeenCalledWith("agent_chat_server_disconnect", { environmentId: "attached-id" });
  });

  it("reads Disconnect's state after and whether run servers were removed", async () => {
    const invoke = fakeInvoke(() => ({ server: { ...STATE, connection: null }, removedRunServers: true }));
    await expect(desktopChatServer(invoke).disconnect()).resolves.toEqual({
      server: { ...STATE, connection: null },
      removedRunServers: true,
    });
    expect(invoke).toHaveBeenCalledWith("agent_chat_server_disconnect", undefined);
  });

  it("passes a refusal's code, sentence and blocking work through", async () => {
    const invoke = fakeInvoke(() => ({
      refused: "workBlocks",
      message: "Chat runs on this chat server are still live or being cleaned up. End them, then try again.",
      blocking: { liveRuns: 2, pendingCleanups: 0 },
    }));
    await expect(desktopChatServer(invoke).setMode("builtIn")).resolves.toMatchObject({
      refused: "workBlocks",
      blocking: { liveRuns: 2, pendingCleanups: 0 },
    });
  });

  it("reads a build without chat as unsupported, answered or rejected", async () => {
    const answered = fakeInvoke(() => ({ refused: "unsupported" }));
    await expect(desktopChatServer(answered).read()).resolves.toEqual({ refused: "unsupported" });
    const thrown = vi.fn(async () => {
      throw CHAT_NOT_BUILT;
    }) as unknown as DesktopInvoke;
    await expect(desktopChatServer(thrown).disconnect()).resolves.toEqual({ refused: "unsupported" });
  });

  it("turns an unreadable answer into a refusal", async () => {
    for (const answer of [
      null,
      "ok",
      { ...STATE, savedMode: "other" },
      { ...STATE, connection: { serverVersion: "0.1.15" } },
      { ...STATE, blocking: null },
      { refused: "somethingNew", message: "x" },
    ]) {
      await expect(desktopChatServer(fakeInvoke(() => answer)).read()).resolves.toEqual(UNREADABLE_ANSWER);
    }
    await expect(desktopChatServer(fakeInvoke(() => ({ server: STATE }))).disconnect())
      .resolves.toEqual(UNREADABLE_ANSWER);
  });

  it("reads an unknown host state as unreachable", async () => {
    const invoke = fakeInvoke(() => ({ ...STATE, hostStatus: { state: "sleeping" } }));
    await expect(desktopChatServer(invoke).read()).resolves.toMatchObject({ hostStatus: { state: "unreachable" } });
  });

  it("never copies a rejected Connect's error, which may hold the link, into the refusal or a log", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const invoke = vi.fn(async () => {
      throw new Error(`invalid args: ${LINK}`);
    }) as unknown as DesktopInvoke;
    const answer = await desktopChatServer(invoke).connect(LINK);
    expect(answer).toEqual(UNREADABLE_ANSWER);
    expect(JSON.stringify(answer)).not.toContain("TEST-PLACEHOLDER");
    expect(JSON.stringify(warn.mock.calls)).not.toContain("TEST-PLACEHOLDER");
  });
});
