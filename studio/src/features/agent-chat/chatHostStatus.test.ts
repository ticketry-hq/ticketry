import { act } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AgentChatEndpoint, ChatHostStatus } from "../../runtime";
import {
  CHAT_HOST_CHECK_TIMEOUT_MS,
  chatHostStatusStore,
  checkChatHostAgain,
  resetChatHostStatusForTests,
  retryChatHost,
  startChatHostStatus,
} from "./chatHostStatus";
import { hostedChatTabState } from "./chatTabStates";

const fake = vi.hoisted(() => {
  let listener: ((status: ChatHostStatus) => void) | null = null;
  return {
    endpoint: vi.fn(async (): Promise<AgentChatEndpoint | null> => null),
    restartHost: vi.fn(async () => true),
    subscribeHostStatus: vi.fn(async (next: (status: ChatHostStatus) => void) => {
      listener = next;
      return () => {};
    }),
    host: (status: ChatHostStatus) => listener?.(status),
  };
});

vi.mock("../../runtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../runtime")>()),
  studioRuntime: () => ({
    agentChat: {
      endpoint: fake.endpoint,
      subscribeHostStatus: fake.subscribeHostStatus,
      restartHost: fake.restartHost,
    },
  }),
}));

const status = (state: ChatHostStatus["state"], reason: string | null = null): ChatHostStatus => ({
  state, reason, found: null, expected: null,
});

function tabState(): string {
  const { status: host, checkTimedOut } = chatHostStatusStore.getState();
  return hostedChatTabState(host, "live", { checkTimedOut }).state;
}

describe("chat host status", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    resetChatHostStatusForTests();
  });

  afterEach(() => {
    resetChatHostStatusForTests();
    vi.useRealTimers();
  });

  it("stops saying Checking after the stated wait with no status event", async () => {
    startChatHostStatus();
    await act(async () => {});
    expect(tabState()).toBe("host-checking");
    act(() => vi.advanceTimersByTime(CHAT_HOST_CHECK_TIMEOUT_MS - 1));
    expect(tabState()).toBe("host-checking");
    act(() => vi.advanceTimersByTime(1));
    expect(tabState()).toBe("host-unknown");
    expect(CHAT_HOST_CHECK_TIMEOUT_MS).toBe(5000);
  });

  it("lets any status event override the unknown state, before or after the wait", async () => {
    startChatHostStatus();
    await act(async () => {});
    act(() => vi.advanceTimersByTime(CHAT_HOST_CHECK_TIMEOUT_MS));
    expect(tabState()).toBe("host-unknown");
    act(() => fake.host(status("failed", "gaveUp")));
    expect(tabState()).toBe("host-failed");

    resetChatHostStatusForTests();
    startChatHostStatus();
    await act(async () => {});
    act(() => fake.host(status("versionMismatch")));
    act(() => vi.advanceTimersByTime(CHAT_HOST_CHECK_TIMEOUT_MS));
    expect(tabState()).toBe("version-mismatch");
  });

  it("checks again without restarting the host, and reads Ready when the endpoint is served", async () => {
    startChatHostStatus();
    await act(async () => {});
    act(() => vi.advanceTimersByTime(CHAT_HOST_CHECK_TIMEOUT_MS));
    await act(async () => { await checkChatHostAgain(); });
    expect(fake.restartHost).not.toHaveBeenCalled();
    expect(tabState()).toBe("host-checking");
    act(() => vi.advanceTimersByTime(CHAT_HOST_CHECK_TIMEOUT_MS));
    expect(tabState()).toBe("host-unknown");

    fake.endpoint.mockResolvedValueOnce({ origin: "http://127.0.0.1:1", environmentId: "e", threads: {} });
    await act(async () => { await checkChatHostAgain(); });
    expect(chatHostStatusStore.getState().status.state).toBe("ready");
  });

  it("reads Off when Retry finds no host to restart", async () => {
    fake.restartHost.mockResolvedValueOnce(false);
    await act(async () => { await retryChatHost(); });
    expect(chatHostStatusStore.getState().status.state).toBe("off");
  });

  it("shows a failed restart with a next step when Retry is refused, never an unhandled rejection", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    fake.restartHost.mockRejectedValueOnce("the chat host is busy");
    await expect(retryChatHost()).resolves.toBeUndefined();
    expect(chatHostStatusStore.getState().status).toMatchObject({
      state: "failed",
      reason: "restartRefused",
    });
    expect(warn).toHaveBeenCalled();
    warn.mockRestore();
  });

  it("shows Starting at once on Retry, and a status event that arrives meanwhile wins", async () => {
    let finish: (value: boolean) => void = () => {};
    fake.restartHost.mockImplementationOnce(() => new Promise<boolean>((resolve) => { finish = resolve; }));
    startChatHostStatus();
    await act(async () => {});
    const retry = retryChatHost();
    expect(chatHostStatusStore.getState().status.state).toBe("starting");
    act(() => fake.host(status("ready")));
    finish(false);
    await act(async () => { await retry; });
    expect(chatHostStatusStore.getState().status.state).toBe("ready");
  });
});
