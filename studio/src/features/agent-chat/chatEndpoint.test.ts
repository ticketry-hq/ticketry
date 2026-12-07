import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AgentChatEndpoint, ChatHostStatus } from "../../runtime";
import { resetChatHostStatusForTests } from "./chatHostStatus";
import {
  resetChatEndpointForTests,
  threadForRun,
  threadUrl,
  useChatEndpoint,
} from "./chatEndpoint";

const endpoint: AgentChatEndpoint = {
  origin: "http://127.0.0.1:3773",
  environmentId: "env 1",
  threads: { "run-1": "thread/1" },
};
const runtime = vi.hoisted(() => ({
  endpoint: vi.fn(),
  hostListener: null as ((status: ChatHostStatus) => void) | null,
}));

vi.mock("../../runtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../runtime")>()),
  studioRuntime: () => ({
    agentChat: {
      endpoint: runtime.endpoint,
      subscribeHostStatus: async (listener: (status: ChatHostStatus) => void) => {
        runtime.hostListener = listener;
        return () => {};
      },
    },
  }),
}));

const status = (state: ChatHostStatus["state"]): ChatHostStatus => ({
  state, reason: null, found: null, expected: null,
});

describe("chat endpoint", () => {
  afterEach(() => {
    // Unmount first: a mounted hook would re-read the endpoint when the
    // resets below publish.
    cleanup();
    resetChatEndpointForTests();
    resetChatHostStatusForTests();
    runtime.endpoint.mockReset();
    runtime.hostListener = null;
    vi.unstubAllEnvs();
  });

  it("reads the endpoint once in a build with chat", async () => {
    runtime.endpoint.mockResolvedValue(endpoint);
    const first = renderHook(() => useChatEndpoint());
    const second = renderHook(() => useChatEndpoint());
    await waitFor(() => expect(first.result.current).toBe(endpoint));
    expect(second.result.current).toBe(endpoint);
    expect(runtime.endpoint).toHaveBeenCalledTimes(1);
  });

  it("reads it again when the chat host comes back up", async () => {
    runtime.endpoint.mockResolvedValueOnce(null).mockResolvedValueOnce(endpoint);
    const { result } = renderHook(() => useChatEndpoint());
    await waitFor(() => expect(runtime.hostListener).not.toBeNull());
    act(() => runtime.hostListener?.(status("starting")));
    await act(async () => {});
    expect(result.current).toBeNull();
    act(() => runtime.hostListener?.(status("ready")));
    await waitFor(() => expect(result.current).toBe(endpoint));
    expect(runtime.endpoint).toHaveBeenCalledTimes(2);
  });

  it("never asks in a production build without the chat flag", async () => {
    vi.stubEnv("PROD", true);
    vi.stubEnv("VITE_TICKETRY_AGENT_CHAT", "");
    const { result } = renderHook(() => useChatEndpoint());
    await act(async () => {});
    expect(result.current).toBeNull();
    expect(runtime.endpoint).not.toHaveBeenCalled();
  });

  it("treats a failed read as no endpoint", async () => {
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    runtime.endpoint.mockRejectedValue(new Error("refused"));
    const { result } = renderHook(() => useChatEndpoint());
    await act(async () => {});
    expect(result.current).toBeNull();
    expect(warn).toHaveBeenCalled();
  });

  it("finds a run's thread and builds T3's thread route", () => {
    expect(threadForRun(endpoint, "run-1")).toBe("thread/1");
    expect(threadForRun(endpoint, "toString")).toBeNull();
    expect(threadForRun(null, "run-1")).toBeNull();
    expect(threadUrl(endpoint, "thread/1")).toBe("http://127.0.0.1:3773/env%201/thread%2F1");
  });
});
