import { describe, expect, it } from "vitest";
import type { InstantRunTicket, SessionTab } from "../agents/terminal";
import { chatTabsFor, type ChatTabSources } from "./chatTabModel";

function tab(id: string, agentRunId?: string): SessionTab {
  return { id, meta: { agentRunId } } as unknown as SessionTab;
}

function ticket(agentRunId: string, overrides: Partial<InstantRunTicket> = {}): InstantRunTicket {
  return {
    agentRunId,
    title: `Chat ${agentRunId}`,
    startedAt: "2026-12-08T10:00:00Z",
    host: "t3_thread",
    t3ThreadId: `thread-${agentRunId}`,
    endedAt: null,
    endKind: null,
    outsideActivityAt: null,
    closedAt: null,
    closedBy: null,
    ...overrides,
  };
}

const none: ChatTabSources = {
  available: true,
  terminalTabs: [],
  hasDevThread: () => false,
  dismissed: new Set(),
  conversationRunId: null,
  tickets: [],
};

describe("chat tabs", () => {
  it("offers a development chat tab beside each terminal run with a thread the user has not closed", () => {
    const threads = new Set(["run-1", "run-2"]);
    const tabs = chatTabsFor({
      ...none,
      terminalTabs: [tab("s1", "run-1"), tab("s2", "run-2"), tab("s3", "run-3"), tab("s4")],
      hasDevThread: (runId) => threads.has(runId),
      dismissed: new Set(["run-2"]),
    });
    expect([...tabs.keys()]).toEqual(["run-1"]);
    expect(tabs.get("run-1")).toMatchObject({ hosted: false, terminalSessionId: "s1", label: "Chat" });
  });

  it("offers the presented Conversation's hosted chat, live or ended, with no terminal", () => {
    const live = chatTabsFor({ ...none, conversationRunId: "chat-1", tickets: [ticket("chat-1")] });
    expect(live.get("chat-1")).toEqual({
      runId: "chat-1",
      hosted: true,
      terminalSessionId: null,
      label: "Chat chat-1",
      ended: false,
      endKind: null,
      outsideActivityAt: null,
    });
    const ended = chatTabsFor({
      ...none,
      conversationRunId: "chat-2",
      dismissed: new Set(["chat-2"]),
      tickets: [ticket("chat-2", {
        endedAt: "2026-12-08T11:00:00Z",
        endKind: "terminated",
        outsideActivityAt: "2026-12-08T11:05:00Z",
      })],
    });
    expect(ended.get("chat-2")).toMatchObject({
      ended: true,
      endKind: "terminated",
      outsideActivityAt: "2026-12-08T11:05:00Z",
    });
  });

  it("offers no hosted tab for a terminal Conversation, another row, or a build without chat", () => {
    const tickets = [ticket("chat-1"), ticket("term-1", { host: "terminal" })];
    expect(chatTabsFor({ ...none, conversationRunId: "term-1", tickets }).size).toBe(0);
    expect(chatTabsFor({ ...none, conversationRunId: null, tickets }).size).toBe(0);
    expect(chatTabsFor({
      ...none, available: false, conversationRunId: "chat-1", tickets,
    }).size).toBe(0);
  });
});
