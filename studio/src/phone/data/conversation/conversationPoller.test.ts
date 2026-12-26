import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { RunConversation } from "../../link/runConversation";
import { createConversationPoller, type ConversationPoller } from "./conversationPoller";

const chat = (sequence: number): RunConversation => ({
  sequence, working: true, entries: [], truncated: false, request: null,
});

const read = vi.fn<(after: number | null) => Promise<RunConversation | { unchanged: true }>>();
const onConversation = vi.fn();
const onFailure = vi.fn();
let poller: ConversationPoller;
let visibility: DocumentVisibilityState;

beforeEach(() => {
  vi.useFakeTimers();
  visibility = "visible";
  vi.spyOn(document, "visibilityState", "get").mockImplementation(() => visibility);
  for (const mock of [read, onConversation, onFailure]) mock.mockReset();
  read.mockResolvedValue({ unchanged: true });
  poller = createConversationPoller({ read, onConversation, onFailure });
});

afterEach(() => {
  poller.stop();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

const pass = (ms: number) => vi.advanceTimersByTimeAsync(ms);

describe("following a chat", () => {
  it("reads the whole chat once, then only what is newer", async () => {
    read.mockResolvedValueOnce(chat(4)).mockResolvedValueOnce({ unchanged: true })
      .mockResolvedValueOnce(chat(6));
    poller.start();
    await pass(3_000);
    expect(read.mock.calls).toEqual([[null], [4], [4]]);
    expect(onConversation.mock.calls.map(([{ sequence }]) => sequence)).toEqual([4, 6]);
  });

  it("looks less often once nothing has happened for a minute, until something does", async () => {
    read.mockResolvedValueOnce(chat(1));
    poller.start();
    await pass(63_000);
    read.mockClear();
    await pass(10_000);
    expect(read).toHaveBeenCalledTimes(2);

    poller.refresh();
    expect(read).toHaveBeenCalledTimes(3);
    await pass(1_500);
    expect(read).toHaveBeenCalledTimes(4);
  });

  it("reads again when asked during a read, which may have missed the reason", async () => {
    let answer = (_: RunConversation) => {};
    read.mockReturnValueOnce(new Promise((resolve) => { answer = resolve; }));
    poller.start();
    poller.refresh();
    poller.refresh();
    expect(read).toHaveBeenCalledTimes(1);
    answer(chat(1));
    await pass(0);
    expect(read).toHaveBeenCalledTimes(2);
  });

  it("waits while the page is hidden and catches up when it is seen", async () => {
    poller.start();
    visibility = "hidden";
    await pass(30_000);
    const before = read.mock.calls.length;
    await pass(30_000);
    expect(read).toHaveBeenCalledTimes(before);
    visibility = "visible";
    document.dispatchEvent(new Event("visibilitychange"));
    expect(read).toHaveBeenCalledTimes(before + 1);
  });

  it("slows down after a failure and goes on", async () => {
    read.mockRejectedValueOnce(new Error("gone"));
    poller.start();
    await pass(4_999);
    expect(onFailure).toHaveBeenCalledTimes(1);
    expect(read).toHaveBeenCalledTimes(1);
    await pass(1);
    expect(read).toHaveBeenCalledTimes(2);
  });

  it("says nothing after it stopped", async () => {
    let answer = (_: RunConversation) => {};
    read.mockReturnValueOnce(new Promise((resolve) => { answer = resolve; }));
    poller.start();
    poller.stop();
    answer(chat(1));
    await pass(10_000);
    expect(onConversation).not.toHaveBeenCalled();
    expect(read).toHaveBeenCalledTimes(1);
  });
});
