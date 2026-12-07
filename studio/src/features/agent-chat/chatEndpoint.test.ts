import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { AgentChatEndpoint } from "../../runtime";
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
const runtime = vi.hoisted(() => ({ endpoint: vi.fn() }));

vi.mock("../../runtime", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../runtime")>()),
  studioRuntime: () => ({ agentChat: { endpoint: runtime.endpoint } }),
}));

describe("chat endpoint", () => {
  afterEach(() => {
    resetChatEndpointForTests();
    runtime.endpoint.mockReset();
  });

  it("reads the endpoint once while the gate is open", async () => {
    window.history.replaceState({}, "", "/?agent-chat=1");
    runtime.endpoint.mockResolvedValue(endpoint);
    const first = renderHook(() => useChatEndpoint());
    const second = renderHook(() => useChatEndpoint());
    await waitFor(() => expect(first.result.current).toBe(endpoint));
    expect(second.result.current).toBe(endpoint);
    expect(runtime.endpoint).toHaveBeenCalledTimes(1);
  });

  it("never asks while the gate is closed", async () => {
    window.history.replaceState({}, "", "/");
    const { result } = renderHook(() => useChatEndpoint());
    await act(async () => {});
    expect(result.current).toBeNull();
    expect(runtime.endpoint).not.toHaveBeenCalled();
  });

  it("treats a failed read as no endpoint", async () => {
    window.history.replaceState({}, "", "/?agent-chat=1");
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
