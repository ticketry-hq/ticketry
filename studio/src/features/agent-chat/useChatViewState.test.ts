import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  beginChatSelection,
  ensureChatStateListener,
  recordChatSelectFailure,
  recordChatState,
  resetChatViewStateForTests,
  useChatViewState,
} from "./useChatViewState";
import type { AgentChatViewsRuntime } from "../../runtime";

describe("useChatViewState", () => {
  afterEach(() => resetChatViewStateForTests());

  it("shows loading at once for each new selection, even after live", () => {
    const { result } = renderHook(() => useChatViewState("run-a"));
    let first = 0;
    act(() => {
      first = beginChatSelection("run-a");
    });
    expect(result.current).toMatchObject({ selection: first, state: "loading" });
    act(() => recordChatState({ runId: "run-a", selection: first, state: "live" }));
    expect(result.current.state).toBe("live");
    act(() => {
      beginChatSelection("run-a");
    });
    expect(result.current.state).toBe("loading");
  });

  it("ignores an event from an older selection of the run", () => {
    const { result } = renderHook(() => useChatViewState("run-a"));
    let older = 0;
    let newer = 0;
    act(() => {
      older = beginChatSelection("run-a");
      newer = beginChatSelection("run-a");
    });
    act(() => recordChatState({ runId: "run-a", selection: older, state: "live" }));
    expect(result.current).toMatchObject({ selection: newer, state: "loading" });
    act(() => recordChatState({ runId: "run-a", selection: newer, state: "returning" }));
    expect(result.current.state).toBe("returning");
  });

  it("keeps runs apart and drops a stale select failure", () => {
    const a = renderHook(() => useChatViewState("run-a"));
    const b = renderHook(() => useChatViewState("run-b"));
    let first = 0;
    act(() => {
      first = beginChatSelection("run-a");
      beginChatSelection("run-b");
      beginChatSelection("run-a");
    });
    act(() => recordChatSelectFailure("run-a", first, "refused"));
    expect(a.result.current.state).toBe("loading");
    act(() => recordChatState({ runId: "run-b", selection: 2, state: "host-unreachable" }));
    expect(b.result.current.state).toBe("host-unreachable");
    expect(a.result.current.state).toBe("loading");
  });

  it("shows a chat on the other chat server as its own state, not a failure (Phase 6 S1)", () => {
    const { result } = renderHook(() => useChatViewState("run-a"));
    let selection = 0;
    act(() => {
      selection = beginChatSelection("run-a");
    });
    act(() => recordChatSelectFailure("run-a", selection, "otherServer"));
    expect(result.current).toMatchObject({ selection, state: "other-server", reason: null });
  });

  it("reloads the page on a hot update instead of restarting the selection counter", () => {
    // Vitest has no `import.meta.hot`, so this guards the source: Vite treats
    // the module as self-accepting only when the literal call is present, and
    // a rerun that restarted `counter` below the host's highest selection
    // would leave every later select ignored.
    const source = readFileSync(resolve(__dirname, "useChatViewState.ts"), "utf8");
    expect(source).toMatch(
      /import\.meta\.hot\.accept\(\(\) => window\.location\.reload\(\)\)/,
    );
  });

  it("registers one state listener per runtime", async () => {
    const subscribeState = vi.fn(async () => () => {});
    const views = { subscribeState } as unknown as AgentChatViewsRuntime;
    await Promise.all([ensureChatStateListener(views), ensureChatStateListener(views)]);
    expect(subscribeState).toHaveBeenCalledTimes(1);
  });
});
