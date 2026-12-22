import { renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useTaskChatHistory } from "../../../agent-chat/useTaskChatHistory";
import { documentOperationName } from "../../../../graphql-foundation/typedDocument";
import { studioApolloClient } from "../../../../shared/apollo/client";
import { readAgentRun, readAgentStatusHolding } from "../../status";
import { replaceAgentStatusSnapshot, switchAgentStatusProject } from "../../status/apolloHolding";
import { installDesktopGraphQlRuntime } from "../../../../test/desktopGraphQlRuntime";
import { InstantRunTicketsDocument } from "../generated/instantRunTickets.documents";
import { useInstantRunTickets } from "../instantRunTickets";
import {
  closeChatConversation,
  createChatConversation,
  endChatConversation,
  reopenChatConversation,
} from "./chatConversationTransport";

const variables = { projectId: "project-1", moduleId: "module-1" };
const ENDED_AT = "2026-12-08T10:05:00Z";

let ticketReads = 0;
let failRefetch = false;
let endRefused = false;
let closeRefused = false;
let closedOnServer = false;
let reopenedOnServer = false;
let heldRead: ((data: unknown) => void) | null = null;
let holdNextRead = false;
let finishStaleTaskRead: (() => void) | null = null;
let holdNextTaskRead = false;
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
    closed_by: null,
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
    closedOnServer = false;
    reopenedOnServer = false;
    heldRead = null;
    holdNextRead = false;
    finishStaleTaskRead = null;
    holdNextTaskRead = false;
    vi.spyOn(console, "warn").mockImplementation(() => {});
    installDesktopGraphQlRuntime(async (document) => {
      const operation = documentOperationName(document);
      if (operation === "InstantRunTickets") {
        ticketReads += 1;
        if (failRefetch) throw new Error("GraphQL adapter blipped");
        const ticket = closedOnServer || reopenedOnServer
          ? {
              ...liveTicket(),
              ended_at: ENDED_AT,
              end_kind: "terminated",
              outside_activity_at: ENDED_AT,
              closed_at: closedOnServer ? CLOSED_AT : null,
              closed_by: closedOnServer ? "t3" : null,
            }
          : liveTicket();
        if (holdNextRead) {
          holdNextRead = false;
          return new Promise((resolve) => { heldRead = () => resolve({ tickets: [ticket] }); }) as never;
        }
        return { tickets: [ticket] } as never;
      }
      if (operation === "TaskChatRuns") {
        const chat = {
          __typename: "AgentRuns", id: "chat-run-1", agent: "claude", status: "terminated",
          startedAt: ENDED_AT, endedAt: ENDED_AT, conversationTitle: "Resize flicker",
          t3ThreadId: "thread-1", outsideActivityAt: ENDED_AT,
          closedAt: closedOnServer ? CLOSED_AT : null, closedBy: closedOnServer ? "t3" : null,
          reopenedAt: reopenedOnServer ? CLOSED_AT : null,
        };
        const list = (nodes: typeof chat[]) => ({ __typename: "AgentRunsConnection", nodes });
        const data = {
          ended: list(closedOnServer || reopenedOnServer ? [] : [chat]),
          reopened: list(reopenedOnServer ? [chat] : []),
          closed: list(closedOnServer ? [chat] : []),
          latest: list([chat]),
        };
        if (holdNextTaskRead) {
          holdNextTaskRead = false;
          return new Promise((resolve) => { finishStaleTaskRead = () => resolve(data); }) as never;
        }
        return data as never;
      }
      if (operation === "EndChatConversation") {
        if (endRefused) throw new Error("database is locked");
        return {
          update_agent_run: { __typename: "AgentRuns", id: "chat-run-1", status: "terminated", endedAt: ENDED_AT },
        } as never;
      }
      if (operation === "CloseChatConversation") {
        if (closeRefused) throw new Error("database is locked");
        closedOnServer = true;
        return {
          update_agent_run: {
            __typename: "AgentRuns", id: "chat-run-1", status: "terminated",
            endedAt: ENDED_AT, closedAt: CLOSED_AT,
          },
        } as never;
      }
      if (operation === "ReopenChatConversation") {
        closedOnServer = false;
        reopenedOnServer = true;
        return {
          update_agent_run: {
            __typename: "AgentRuns", id: "chat-run-1", status: "terminated",
            endedAt: ENDED_AT, closedAt: null, closedBy: null, reopenedAt: CLOSED_AT,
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

  it("a list read that left before the close and lands after it does not bring the row back", async () => {
    const { result } = renderHook(() => useInstantRunTickets("project-1", "module-1"));
    await vi.waitFor(() => expect(result.current.map((ticket) => ticket.agentRunId)).toEqual(["chat-run-1"]));
    holdNextRead = true;
    const holding = [...studioApolloClient().getObservableQueries("all")].find(
      (query) => documentOperationName(query.options.query) === "InstantRunTickets",
    );
    const earlier = holding!.refetch().catch(() => undefined);
    await vi.waitFor(() => expect(heldRead).not.toBeNull());
    await closeChatConversation("chat-run-1");
    await vi.waitFor(() => expect(result.current).toEqual([]));
    heldRead!(undefined);
    await earlier;
    expect(cachedTicket()).toMatchObject({ closed_at: CLOSED_AT });
    expect(result.current).toEqual([]);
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

  it("an older closed-list response cannot hide a reopened chat, even if its refresh fails", async () => {
    await closeChatConversation("chat-run-1");
    expect(cachedTicket()).toMatchObject({ closed_at: CLOSED_AT, outside_activity_at: ENDED_AT });
    const { result } = renderHook(() => useInstantRunTickets("project-1", "module-1"));
    expect(result.current).toEqual([]);
    holdNextRead = true;
    const holding = [...studioApolloClient().getObservableQueries("all")].find(
      (query) => documentOperationName(query.options.query) === "InstantRunTickets",
    );
    const earlier = holding!.refetch().catch(() => undefined);
    await vi.waitFor(() => expect(heldRead).not.toBeNull());
    failRefetch = true;

    await reopenChatConversation("chat-run-1");
    await vi.waitFor(() => expect(result.current[0]).toMatchObject({
      agentRunId: "chat-run-1", closedAt: null, outsideActivityAt: ENDED_AT,
    }));
    heldRead!(undefined);
    await earlier;
    expect(cachedTicket()).toMatchObject({
      ended_at: ENDED_AT, closed_at: null, closed_by: null, outside_activity_at: ENDED_AT,
    });
    expect(result.current[0]?.agentRunId).toBe("chat-run-1");
  });

  it("a delayed ticket history read cannot hide the reopened tab or bring its Resume entry back", async () => {
    closedOnServer = true;
    const { result } = renderHook(() => useTaskChatHistory("task-1", "project-1", "module-1", null));
    await vi.waitFor(() => expect(result.current.closedChats).toHaveLength(1));
    holdNextTaskRead = true;
    const query = [...studioApolloClient().getObservableQueries("all")].find(
      (candidate) => documentOperationName(candidate.options.query) === "TaskChatRuns",
    )!;
    const earlier = query.refetch().catch(() => undefined);
    await vi.waitFor(() => expect(finishStaleTaskRead).not.toBeNull());
    await reopenChatConversation("chat-run-1");
    expect(readAgentRun("chat-run-1")).toMatchObject({ closed_at: null, reopened_at: CLOSED_AT });
    await vi.waitFor(() => expect(result.current.closedChats).toHaveLength(0));
    finishStaleTaskRead!();
    await earlier;
    expect(result.current.closedChats).toHaveLength(0);
    expect(result.current.runs).toEqual([expect.objectContaining({
      agent_run_id: "chat-run-1", closed_at: null, reopened_at: CLOSED_AT,
      outside_activity_at: ENDED_AT,
    })]);
  });
});
