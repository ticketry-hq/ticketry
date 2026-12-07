import { describe, expect, it } from "vitest";
import type { SessionTab } from "../agents/terminal";
import { chatTabRunIds } from "./useChatTabs";

function tab(id: string, agentRunId?: string): SessionTab {
  return { id, meta: { agentRunId } } as unknown as SessionTab;
}

describe("chat tabs", () => {
  it("offers a chat tab for each run with a thread that the user has not closed", () => {
    const tabs = [tab("s1", "run-1"), tab("s2", "run-2"), tab("s3", "run-3"), tab("s4")];
    const threads = new Set(["run-1", "run-2"]);
    expect([...chatTabRunIds(tabs, (runId) => threads.has(runId), new Set(["run-2"]))])
      .toEqual(["run-1"]);
  });

  it("offers none without threads", () => {
    expect(chatTabRunIds([tab("s1", "run-1")], () => false, new Set()).size).toBe(0);
  });
});
