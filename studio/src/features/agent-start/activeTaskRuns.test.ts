import { describe, expect, it } from "vitest";
import { leadingRun, runningText, type ActiveTaskRun } from "./activeTaskRuns";

const run = (over: Partial<ActiveTaskRun>): ActiveTaskRun =>
  ({ runId: "a", state: "working", name: "Opus 5.5", macName: null, remote: false, chat: true, ...over });

describe("runningText", () => {
  it("names the agent at work", () => {
    expect(runningText([run({})])).toEqual({ text: "Opus 5.5 is working on this", attention: false });
  });

  it("puts one waiting on the person first and counts the rest", () => {
    const runs = [run({}), run({ runId: "b", name: "GPT-6.3 Astra", state: "needs_input" })];
    expect(leadingRun(runs)?.runId).toBe("b");
    expect(runningText(runs)).toEqual({ text: "GPT-6.3 Astra is waiting for your answer · 1 more", attention: true });
  });
});
