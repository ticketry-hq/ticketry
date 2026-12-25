import { applyAgentRunState, readAgentStatusHolding } from "../../../features/agents/status/apolloHolding";
import { CHAT_RUN_HOST, isChatHostedRun } from "../../../features/agents/status/holdingRunHost";
import { EndChatConversationDocument } from "../../../features/agents/terminal/generated/endChatConversation.documents";
import { UpdateTerminalSessionDocument } from "../../../features/agents/terminal/generated/terminalSessions.documents";
import { executeTaskSubtree } from "../../../features/execution/mutationTransport";
import { TransitionWorkTrackerWorkItemDocument } from "../../../features/work-items/generated/workItems.documents";
import { runWorkItemNow } from "../../../features/work-items/internal/runNowTransport";
import { compactWorktrackerId, publicWorktrackerId } from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import type { PhoneLink } from "../../link/phoneLink";
import type { ActionResult, Connection, MoveOption, PhoneActions } from "../phoneData";
import { createConversationActions } from "./conversationActions";
import { createIdeaCapture, NoStoryTypeError } from "./ideaCapture";
import {
  conversationStartMessage,
  failureMessage,
  notConnectedMessage,
  retryNeeds,
} from "./refusalMessages";

export interface PhoneActionsOptions {
  readonly link: PhoneLink;
  connection(): Connection;
  projectId(): string | null;
  moveOptions(ticketId: string): readonly MoveOption[];
  reloadTickets(): Promise<void>;
  reloadConversations(): Promise<void>;
  /** The person just spoke in this chat. */
  onSpoke(runId: string): void;
}

const refused = (message: string) => ({ ok: false, message }) as const;
const done = { ok: true, value: undefined } as const;

/** Every write the phone makes. None throws: a failure is a sentence to show. */
export function createPhoneActions(options: PhoneActionsOptions): PhoneActions {
  const { link } = options;
  const ideas = createIdeaCapture(options);
  const conversations = createConversationActions(options);

  async function whenLive<T>(
    act: () => Promise<ActionResult<T>>,
    explain: (error: unknown) => string = failureMessage,
  ): Promise<ActionResult<T>> {
    const offline = notConnectedMessage(options.connection());
    if (offline) return refused(offline);
    try {
      return await act();
    } catch (error) {
      return { ...refused(explain(error)), ...retryNeeds(error) };
    }
  }

  async function endChat(runId: string): Promise<void> {
    const { data } = await studioApolloClient().mutate({
      mutation: EndChatConversationDocument,
      variables: { id: runId },
    });
    applyAgentRunState(runId, "exited", data?.update_agent_run.endedAt ?? new Date().toISOString());
  }

  /**
   * A chat that failed stays open on the Mac until someone ends it, and counts
   * as the ticket's agent for as long. Ended first, it makes way: the one
   * started now takes its place in the workflow, and its failure stays gone.
   */
  async function endFailedChats(ticketId: string): Promise<void> {
    const failed = Object.values(readAgentStatusHolding().runs).filter((run) =>
      run.state === "error" && isChatHostedRun(run) && !run.board_location?.remote
      && run.task_id !== null && publicWorktrackerId(run.task_id) === ticketId);
    // The start stands either way, and the failure can still be cleared by hand.
    await Promise.allSettled(failed.map((run) => endChat(run.agent_run_id)));
  }

  return {
    start: ({ requestId, ticketId, agent }) => whenLive(async () => {
      await endFailedChats(ticketId);
      await link.post("/runs/start", {
        requestId, issueId: ticketId, ...(agent && { provider: agent }),
      });
      return done;
    }),

    buildNow: ({ requestId, ticketId }) => whenLive(async () => {
      await endFailedChats(ticketId);
      await runWorkItemNow(ticketId, CHAT_RUN_HOST, undefined, requestId);
      return done;
    }),

    startGroup: ({ ticketId }) => whenLive(async () => {
      const { launched } = await executeTaskSubtree(ticketId, "serial");
      return launched.length > 0
        ? done
        : refused("One of its sub-tickets may already be running, or they all wait for other tickets.");
    }),

    stop: ({ runId }) => whenLive(async () => {
      const run = readAgentStatusHolding().runs[runId];
      if (run?.board_location?.remote) {
        return refused(`This agent runs on ${run.board_location.mac_name}. Stop it there.`);
      }
      // Gone from the board means it ended between the look and the tap.
      if (!run || run.state === "exited") return done;
      if (isChatHostedRun(run)) {
        await endChat(runId);
        return done;
      }
      await studioApolloClient().mutate({
        mutation: UpdateTerminalSessionDocument,
        variables: { agentRunId: runId, terminationRequestId: crypto.randomUUID() },
      });
      applyAgentRunState(runId, "exited", new Date().toISOString());
      return done;
    }),

    move: ({ ticketId, stateId }) => whenLive(async () => {
      const target = options.moveOptions(ticketId).find(({ state }) => state.id === stateId);
      if (target?.current) return { ok: true, value: { arrival: null } };
      await studioApolloClient().mutate({
        mutation: TransitionWorkTrackerWorkItemDocument,
        variables: {
          id: compactWorktrackerId(ticketId),
          targetStateId: compactWorktrackerId(stateId),
        },
      });
      return { ok: true, value: { arrival: target?.arrival ?? null } };
    }),

    captureIdea: (idea) => whenLive(async () => {
      try {
        return { ok: true, value: { ticketId: await ideas.capture(idea) } };
      } catch (error) {
        if (!(error instanceof NoStoryTypeError)) throw error;
        return refused("This project has no Story type. Add one in Ticketry on the Mac.");
      }
    }),

    reply: ({ requestId, runId, text }) => whenLive(async () => {
      const { delivery } = await link.post<{ delivery: "sent" | "inFlight" | "rejected" }>(
        `/runs/${runId}/reply`,
        { requestId, text },
      );
      options.onSpoke(runId);
      return delivery === "rejected"
        ? { ...refused("The agent did not take this message."), spent: true }
        : done;
    }),

    answer: ({ requestId, runId, personRequestId, answer }) => whenLive(async () => {
      try {
        await link.post(`/runs/${runId}/answer`, { requestId, personRequestId, answer });
        return done;
      } finally {
        // Refused as already answered: the chat has moved on, so show where to.
        options.onSpoke(runId);
      }
    }),

    startConversation: (input) => whenLive(
      async () => ({ ok: true, value: { runId: await conversations.start(input) } }),
      conversationStartMessage,
    ),
    renameConversation: (input) => whenLive(async () => {
      await conversations.rename(input);
      return done;
    }),
    closeConversation: (input) => whenLive(async () => {
      await conversations.close(input);
      return done;
    }),
    acknowledgeActivity: (input) => whenLive(async () => {
      await conversations.acknowledge(input);
      return done;
    }),
  };
}
