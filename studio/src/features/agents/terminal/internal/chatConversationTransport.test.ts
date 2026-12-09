import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { documentOperationName } from "../../../../graphql-foundation/typedDocument";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { readAgentStatusHolding } from "../../status";
import { replaceAgentStatusSnapshot, switchAgentStatusProject } from "../../status/apolloHolding";
import { installDesktopGraphQlRuntime } from "../../../../test/desktopGraphQlRuntime";
import { InstantRunTicketsDocument } from "../generated/instantRunTickets.documents";
import { useInstantRunTickets } from "../instantRunTickets";
import {
  closeChatConversation,
  createChatConversation,
  endChatConversation,
} from "./chatConversationTransport";

const variables = { projectId: "project-1", moduleId: "module-1" };
const ENDED_AT = "2026-12-08T10:05:00Z";

let ticketReads = 0;
let failRefetch = false;
let endRefused = false;
let closeRefused = false;
const CLOSED_AT = "2026-12-08T10:06:00Z";

function liveTicket() {
  return {
    __typename: "InstantRunTicket",
    agent_run_id: "chat-run-1",
    title: "Resize flicker",
    user_title: null,
    started_at: "2026-12-08T10:00:00Z",
    host: "t3_thread",
    t3_thread_id: "thread-1",
    ended_at: null,
    end_kind: null,
    outside_activity_at: null,
    closed_at: null,
  };
}

function cachedTicket() {
  return studioApolloClient().cache.readQuery({ query: InstantRunTicketsDocument, variables })
    ?.tickets.find((ticket) => ticket.agent_run_id === "chat-run-1");
}

describe("chat conversation transport", () => {
  let stopWatching = () => {};

  beforeEach(async () => {
    ticketReads = 0;
    failRefetch = false;
    endRefused = false;
    closeRefused = false;
    vi.spyOn(console, "warn").mockImplementation(() => {});
    installDesktopGraphQlRuntime(async (document) => {
      const operation = documentOperationName(document);
      if (operation === "InstantRunTickets") {
        ticketReads += 1;
        if (failRefetch) throw new Error("GraphQL adapter blipped");
        return { tickets: [liveTicket()] } as never;
      }
      if (operation === "EndChatConversation") {
        if (endRefused) throw new Error("database is locked");
        return {
          update_agent_run: { __typename: "AgentRuns", id: "chat-run-1", status: "terminated", endedAt: ENDED_AT },
        } as never;
      }
      if (operation === "CloseChatConversation") {
        if (closeRefused) throw new Error("database is locked");
        return {
          update_agent_run: {
            __typename: "AgentRuns", id: "chat-run-1", status: "terminated",
            endedAt: ENDED_AT, closedAt: CLOSED_AT,
          },
        } as never;
      }
      if (operation === "CreateAgentRun") {
        return {
          agent_run_create: { __typename: "AgentRuns", id: "chat-run-2", agent: "claude", host: "t3_thread" },
        } as never;
      }
      throw new Error(`unexpected ${operation}`);
    });
    await studioApolloClient().clearStore();
    // The Conversations list, mounted, as the app holds it.
    const watched = studioApolloClient()
      .watchQuery({ query: InstantRunTicketsDocument, variables })
      .subscribe(() => {});
    stopWatching = () => watched.unsubscribe();
    await vi.waitFor(() => expect(cachedTicket()).toMatchObject({ ended_at: null }));
  });

  afterEach(() => {
    stopWatching();
    vi.restoreAllMocks();
  });

  it("a committed end marks the row ended from its result, even when the refresh after it fails", async () => {
    failRefetch = true;
    await expect(endChatConversation("chat-run-1")).resolves.toBeUndefined();
    expect(ticketReads).toBeGreaterThan(1);
    expect(cachedTicket()).toMatchObject({ ended_at: ENDED_AT, end_kind: "terminated" });
  });

  it("only a refused end is an end failure, and it leaves the row live", async () => {
    endRefused = true;
    await expect(endChatConversation("chat-run-1")).rejects.toThrow();
    expect(cachedTicket()).toMatchObject({ ended_at: null, end_kind: null });
  });

  it("a created chat resolves as created when the refresh after it fails", async () => {
    failRefetch = true;
    await expect(createChatConversation({ ...variables, prompt: "Explain the flicker" }))
      .resolves.toMatchObject({ agentRunId: "chat-run-2" });
  });

  it("a committed close removes the row at once from its result, even when the refresh after it fails", async () => {
    const { result } = renderHook(() => useInstantRunTickets("project-1", "module-1"));
    await vi.waitFor(() => expect(result.current.map((ticket) => ticket.agentRunId)).toEqual(["chat-run-1"]));
    failRefetch = true;
    await expect(closeChatConversation("chat-run-1")).resolves.toBeUndefined();
    expect(ticketReads).toBeGreaterThan(1);
    expect(cachedTicket()).toMatchObject({ ended_at: ENDED_AT, closed_at: CLOSED_AT });
    await vi.waitFor(() => expect(result.current).toEqual([]));
  });

  it("a committed close of an ended ticket chat marks its held run closed with no stream event", async () => {
    // The ticket's Chat tab reads the status holding. Closing an ended chat
    // ends nothing, so no status event follows: the close's result must reach it.
    switchAgentStatusProject("project-1");
    replaceAgentStatusSnapshot("project-1", [{
      agent_run_id: "chat-run-1", task_id: "task-1", module_id: "module-1", scope: "task",
      host: "t3_thread", state: "exited", updated_at: ENDED_AT, closed_at: null,
    }], []);
    failRefetch = true;
    await closeChatConversation("chat-run-1");
    expect(readAgentStatusHolding().runs["chat-run-1"]).toMatchObject({ closed_at: CLOSED_AT });
  });

  it("a refused close throws and leaves the row open and live", async () => {
    closeRefused = true;
    await expect(closeChatConversation("chat-run-1")).rejects.toThrow();
    expect(cachedTicket()).toMatchObject({ ended_at: null, closed_at: null });
  });
});
