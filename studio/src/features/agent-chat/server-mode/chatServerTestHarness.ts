import { vi } from "vitest";
import { initializeStudioRuntime, studioRuntime, type ChatHostStatus } from "../../../runtime";
import type {
  ChatServerAnswer,
  ChatServerConnection,
  ChatServerDisconnectAnswer,
  ChatServerMode,
  ChatServerRefusal,
  ChatServerState,
} from "../../../runtime/chatServerPayload";
import type { ChatServerRuntime } from "../../../runtime/contract";

// Test support: a fake chat-server runtime added to whatever agent chat
// runtime is installed (see test/chatHostInstallFixture.ts). No network: the
// origins and links here are placeholders on the stand-in port range.

/** A placeholder pairing link; never a real one. */
export const PLACEHOLDER_LINK = "http://127.0.0.1:47341/pair#token=TEST-PLACEHOLDER";
export const NOT_A_LINK = "http://127.0.0.1:47341/settings";

export const HOST_READY: ChatHostStatus = { state: "ready", reason: null, found: null, expected: null };
export const HOST_UNREACHABLE: ChatHostStatus = { state: "unreachable", reason: null, found: null, expected: null };
export function hostFailed(reason: string): ChatHostStatus {
  return { state: "failed", reason, found: null, expected: null };
}

const DAY_MS = 24 * 60 * 60 * 1000;

export function connectionFor(
  serverVersion = "0.1.14",
  expiresInDays = 30,
): ChatServerConnection {
  return { serverVersion, protocol: 3, expiresAt: new Date(Date.now() + expiresInDays * DAY_MS).toISOString() };
}

export function serverState(overrides: Partial<ChatServerState> = {}): ChatServerState {
  return {
    savedMode: "builtIn",
    launchMode: "builtIn",
    connection: null,
    hostStatus: HOST_READY,
    blocking: { liveRuns: 0, pendingCleanups: 0 },
    overriddenBy: null,
    ...overrides,
  };
}

type Answer<T> = T | ChatServerRefusal | ((input: string) => T | ChatServerRefusal);

/**
 * A fake runtime over one current state. By default setMode saves the mode,
 * connect saves `connectsTo` (or refuses), disconnect forgets the
 * connection; `next` overrides the next answer of a command.
 */
export function fakeChatServer(initial: ChatServerState) {
  let current = initial;
  const next: Partial<{
    read: Answer<ChatServerState>;
    connect: Answer<ChatServerState>;
    setMode: Answer<ChatServerState>;
    disconnect: Answer<ChatServerDisconnectAnswer>;
  }> = {};
  const take = <T>(command: keyof typeof next, input: string, fallback: () => T): T | ChatServerRefusal => {
    const queued = next[command] as Answer<T> | undefined;
    delete next[command];
    if (queued === undefined) return fallback();
    const answer = typeof queued === "function" ? (queued as (input: string) => T | ChatServerRefusal)(input) : queued;
    if (!("refused" in (answer as object))) {
      current = "server" in (answer as object) ? (answer as { server: ChatServerState }).server : answer as ChatServerState;
    }
    return answer;
  };
  const runtime: ChatServerRuntime = {
    read: vi.fn(async (): Promise<ChatServerAnswer> => take("read", "", () => current)),
    connect: vi.fn(async (link: string): Promise<ChatServerAnswer> =>
      take("connect", link, () => {
        current = { ...current, connection: connectionFor() };
        return current;
      })),
    setMode: vi.fn(async (mode: ChatServerMode): Promise<ChatServerAnswer> =>
      take("setMode", mode, () => {
        current = { ...current, savedMode: mode };
        return current;
      })),
    disconnect: vi.fn(async (): Promise<ChatServerDisconnectAnswer> =>
      take("disconnect", "", () => {
        current = { ...current, connection: null };
        return { server: current, removedRunServers: true };
      })),
  };
  return {
    runtime,
    next,
    get state() {
      return current;
    },
    set(state: ChatServerState) {
      current = state;
    },
  };
}

export type FakeChatServer = ReturnType<typeof fakeChatServer>;

/** Adds `server` to the installed agent chat runtime (installChatHostRuntime first). */
export function addChatServerRuntime(server: FakeChatServer): void {
  const runtime = studioRuntime();
  if (!runtime.agentChat) throw new Error("install an agent chat runtime first");
  initializeStudioRuntime({ ...runtime, agentChat: { ...runtime.agentChat, server: server.runtime } });
}
