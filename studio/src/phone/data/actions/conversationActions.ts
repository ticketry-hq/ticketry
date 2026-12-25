import {
  applyAgentRunState,
  upsertAgentRun,
  writeAgentRunHostFacts,
} from "../../../features/agents/status/apolloHolding";
import { CHAT_RUN_HOST } from "../../../features/agents/status/holdingRunHost";
import { AcknowledgeChatOutsideActivityDocument } from "../../../features/agents/terminal/generated/acknowledgeOutsideActivity.documents";
import { CreateAgentRunDocument } from "../../../features/agents/terminal/generated/agentRunCreate.documents";
import { CloseChatConversationDocument } from "../../../features/agents/terminal/generated/closeChatConversation.documents";
import { UpdateInstantConversationTitleDocument } from "../../../features/agents/terminal/generated/updateInstantConversationTitle.documents";
import { studioApolloClient } from "../../../shared/apollo/client";
import { writeCommittedConversationTitle } from "../../../shared/apollo/committedConversationTitle";
import type { PhoneActions } from "../phoneData";

type Input<Name extends keyof PhoneActions> = Parameters<PhoneActions[Name]>[0];

export interface ConversationActions {
  /** Answers with the run's id. */
  start(input: Input<"startConversation">): Promise<string>;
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
  const starting = new Map<string, Promise<string>>();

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

  async function create({ requestId, moduleId, agent, text }: Input<"startConversation">) {
    const projectId = options.projectId();
    if (!projectId) throw new Error("There is no project yet.");
    const { data } = await studioApolloClient().mutate({
      mutation: CreateAgentRunDocument,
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
    // On the board before the stream has announced it, so the chat can open.
    upsertAgentRun({
      agent_run_id: run.id,
      project_id: projectId,
      task_id: null,
      module_id: moduleId,
      agent: run.agent,
      scope: "instant",
      host: CHAT_RUN_HOST,
      state: "starting",
      effective_state: "starting",
      started_at: new Date().toISOString(),
      updated_at: BEFORE_THE_MAC,
      output_sequence: 0,
    });
    refresh();
    return run.id;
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
      writeAgentRunHostFacts(runId, { closed_at: closedAt });
      applyAgentRunState(runId, "exited", closedAt);
      writeRow(runId, { closed_at: closedAt });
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
