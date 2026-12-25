import {
  applyAgentRunState,
  upsertAgentRun,
  writeAgentRunHostFacts,
} from "../../../features/agents/status/apolloHolding";
import { CHAT_RUN_HOST } from "../../../features/agents/status/holdingRunHost";
import { AcknowledgeChatOutsideActivityDocument } from "../../../features/agents/terminal/generated/acknowledgeOutsideActivity.documents";
import {
  CreateAgentRunDocument,
  type CreateAgentRunMutation,
} from "../../../features/agents/terminal/generated/agentRunCreate.documents";
import { CloseChatConversationDocument } from "../../../features/agents/terminal/generated/closeChatConversation.documents";
import { UpdateInstantConversationTitleDocument } from "../../../features/agents/terminal/generated/updateInstantConversationTitle.documents";
import { publicWorktrackerTimestamp } from "../../../shared/api/generatedWorktracker";
import { studioApolloClient } from "../../../shared/apollo/client";
import { writeCommittedConversationTitle } from "../../../shared/apollo/committedConversationTitle";
import type { PhoneActions } from "../phoneData";
import { CLOSED_SINCE, DID_NOT_START } from "./refusalMessages";
import { refused } from "./whenLive";

type StartedRun = CreateAgentRunMutation["agent_run_create"];
type StartAnswer = Awaited<ReturnType<PhoneActions["startConversation"]>>;
type Input<Name extends keyof PhoneActions> = Parameters<PhoneActions[Name]>[0];

export interface ConversationActions {
  /** Refuses a repeat whose first try never started, or was closed since. */
  start(input: Input<"startConversation">): Promise<StartAnswer>;
  rename(input: Input<"renameConversation">): Promise<void>;
  close(input: Input<"closeConversation">): Promise<void>;
  acknowledge(input: Input<"acknowledgeActivity">): Promise<void>;
}

/** Older than anything the Mac says of the run, so its first word replaces this. */
const BEFORE_THE_MAC = "1970-01-01T00:00:00Z";

/** The writes of conversations. They throw what the Mac refused with. */
export function createConversationActions(options: {
  projectId(): string | null;
  reloadConversations(): Promise<void>;
}): ConversationActions {
  /** By request id: a sheet closed and opened again waits for the answer of the first try. */
  const starting = new Map<string, Promise<StartAnswer>>();

  // The write stands without it, and the live connection reads the list again.
  const refresh = () => void options.reloadConversations().catch(() => {});

  /** The Mac's list says it too, but only once it has been read again. */
  function writeRow(runId: string, fields: Record<string, string | null>): void {
    const { cache } = studioApolloClient();
    cache.modify({
      id: cache.identify({ __typename: "InstantRunTicket", agent_run_id: runId }),
      fields: Object.fromEntries(
        Object.entries(fields).map(([name, value]) => [name, () => value]),
      ),
    });
  }

  /** Closed, whatever this phone still holds of it. */
  function takeOffTheBoard(runId: string, closedAt: string, endedAt: string): void {
    writeAgentRunHostFacts(runId, { closed_at: closedAt });
    applyAgentRunState(runId, "exited", endedAt);
    writeRow(runId, { closed_at: closedAt });
  }

  /** On the board before the stream or the list has it, so the chat can open. */
  function putOnTheBoard(run: StartedRun, projectId: string, moduleId: string): void {
    const state = !run.endedAt ? "starting" : run.status === "lost" ? "lost" : "exited";
    upsertAgentRun({
      agent_run_id: run.id,
      project_id: projectId,
      task_id: null,
      module_id: moduleId,
      agent: run.agent,
      scope: "instant",
      host: CHAT_RUN_HOST,
      state,
      effective_state: state,
      ...(!run.endedAt && { started_at: new Date().toISOString() }),
      updated_at: run.endedAt ? publicWorktrackerTimestamp(run.endedAt) : BEFORE_THE_MAC,
      output_sequence: 0,
    });
  }

  async function create(
    { requestId, moduleId, agent, text }: Input<"startConversation">,
  ): Promise<StartAnswer> {
    const projectId = options.projectId();
    if (!projectId) throw new Error("There is no project yet.");
    const { data } = await studioApolloClient().mutate({
      mutation: CreateAgentRunDocument,
      // The stream may have said more of this run while the answer was on its way.
      fetchPolicy: "no-cache",
      variables: {
        input: {
          clientRequestId: requestId,
          projectId,
          moduleId,
          prompt: text,
          ...(agent && { provider: agent }),
        },
      },
    });
    const run = data?.agent_run_create;
    if (!run) throw new Error("The Mac answered without a run.");
    refresh();
    // A repeat answers with the run its first try made, however that one went.
    // Refused for good: only a new request can start another.
    if (run.status === "failed") return { ...refused(DID_NOT_START), spent: true };
    if (run.closedAt) {
      takeOffTheBoard(run.id, run.closedAt, run.endedAt ?? run.closedAt);
      return { ...refused(CLOSED_SINCE), spent: true };
    }
    putOnTheBoard(run, projectId, moduleId);
    return { ok: true, value: { runId: run.id } };
  }

  return {
    start(input) {
      const current = starting.get(input.requestId);
      if (current) return current;
      const attempt = create(input).finally(() => starting.delete(input.requestId));
      starting.set(input.requestId, attempt);
      return attempt;
    },

    async rename({ runId, title }) {
      const { data } = await studioApolloClient().mutate({
        mutation: UpdateInstantConversationTitleDocument,
        variables: { agentRunId: runId, title },
      });
      const saved = data?.run?.conversationTitle;
      if (saved) writeCommittedConversationTitle(studioApolloClient().cache, runId, saved);
      refresh();
    },

    async close({ runId }) {
      const { data } = await studioApolloClient().mutate({
        mutation: CloseChatConversationDocument,
        variables: { id: runId },
      });
      const closedAt = data?.update_agent_run.closedAt ?? new Date().toISOString();
      takeOffTheBoard(runId, closedAt, closedAt);
      refresh();
    },

    async acknowledge({ runId }) {
      await studioApolloClient().mutate({
        mutation: AcknowledgeChatOutsideActivityDocument,
        variables: { id: runId },
      });
      writeAgentRunHostFacts(runId, { outside_activity_at: null });
      writeRow(runId, { outside_activity_at: null });
      refresh();
    },
  };
}
