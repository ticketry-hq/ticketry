import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { createAutomationAttemptQueue } from "./automationAttemptQueue";
import type { AttemptChange } from "./automationAttemptRows";

const change = (attemptId: string): AttemptChange => ({
  kind: "drop", rootAttemptId: attemptId, attemptId,
});

describe("automation attempt queue", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it("applies a few attempts at once each, however close together", () => {
    const apply = vi.fn();
    const queue = createAutomationAttemptQueue(apply, 100);
    queue.record(change("a"));
    expect(apply).toHaveBeenCalledTimes(1);
    queue.record(change("b"));
    expect(apply).toHaveBeenLastCalledWith([change("b")]);
    vi.advanceTimersByTime(500);
    expect(apply).toHaveBeenCalledTimes(2);
  });

  it("gathers a burst, in order, until a window closes with nothing waiting", () => {
    const applied: string[][] = [];
    const queue = createAutomationAttemptQueue(
      (changes) => void applied.push(changes.map((item) => (item as { attemptId: string }).attemptId)),
      100,
    );

    for (let index = 0; index < 3; index += 1) queue.record(change(`first-${index}`));
    expect(applied).toHaveLength(3);
    queue.record(change("b"));
    queue.record(change("c"));
    expect(applied).toHaveLength(3);
    vi.advanceTimersByTime(100);
    expect(applied.slice(3)).toEqual([["b", "c"]]);

    // The burst goes on: it stays gathered until a window closes empty.
    queue.record(change("d"));
    expect(applied).toHaveLength(4);
    vi.advanceTimersByTime(100);
    expect(applied).toHaveLength(5);
    vi.advanceTimersByTime(100);
    queue.record(change("e"));
    expect(applied.at(-1)).toEqual(["e"]);
  });

  it("applies waiting attempts on a flush and does not apply them again", () => {
    const apply = vi.fn();
    const queue = createAutomationAttemptQueue(apply, 100);
    for (let index = 0; index < 5; index += 1) queue.record(change(`${index}`));
    expect(apply).toHaveBeenCalledTimes(3);
    queue.flush();
    expect(apply).toHaveBeenLastCalledWith([change("3"), change("4")]);
    // What follows the replay is live again, so it shows at once.
    queue.record(change("live"));
    expect(apply).toHaveBeenLastCalledWith([change("live")]);
    vi.advanceTimersByTime(500);
    expect(apply).toHaveBeenCalledTimes(5);
  });
});
