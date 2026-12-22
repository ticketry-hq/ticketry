import { describe, expect, it } from "vitest";
import type { InstantRunTicket } from "../../agents/terminal";
import {
  countEndedConversationsSince,
  endedChatConversations,
} from "./endedConversationsToday";

const NOW = Date.parse("2026-12-08T12:00:00Z");
const DAY = 24 * 60 * 60 * 1000;

function chat(agentRunId: string, endedAt: string | null, host = "t3_thread"): InstantRunTicket {
  return {
    agentRunId,
    title: agentRunId,
    startedAt: "2026-12-08T09:00:00Z",
    host,
    t3ThreadId: host === "t3_thread" ? `thread-${agentRunId}` : null,
    endedAt,
    endKind: endedAt ? "terminated" : null,
    outsideActivityAt: null,
    closedAt: null,
    closedBy: null,
  };
}

describe("ended conversations today", () => {
  it("counts an ended chat from its ticket row once, even when another source has it", () => {
    const tickets = [
      chat("chat-1", "2026-12-08T11:00:00Z"),
      chat("chat-live", null),
      chat("term-1", "2026-12-08T11:00:00Z", "terminal"),
    ];
    expect(endedChatConversations(tickets)).toEqual([
      { agent_run_id: "chat-1", scope: "instant", endedAt: "2026-12-08T11:00:00Z" },
    ]);
    expect(countEndedConversationsSince([
      ...endedChatConversations(tickets),
      { agent_run_id: "chat-1", scope: "instant", endedAt: "2026-12-08T11:00:05Z" },
    ], NOW - DAY)).toBe(1);
  });

  it("does not count a chat that ended more than a day ago", () => {
    expect(countEndedConversationsSince(
      endedChatConversations([chat("chat-old", "2026-12-07T11:59:00Z")]),
      NOW - DAY,
    )).toBe(0);
  });
});
