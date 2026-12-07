import { studioRuntime } from "../../../../runtime";
import type { WorkTrackerGraphQlExecute } from "../../../../runtime/contract";
import { graphQlMutationError } from "../../../../shared/api/graphqlError";
import { ApiError } from "../../../../shared/api/errors";
import { refreshTerminalHoldings } from "../refresh";
import { CreateAgentRunDocument } from "../generated/agentRunCreate.documents";
import { AcknowledgeChatOutsideActivityDocument } from "../generated/acknowledgeOutsideActivity.documents";
import { EndChatConversationDocument } from "../generated/endChatConversation.documents";

/**
 * Chat conversations are Agent Runs on the chat host. They are created by
 * `agent_run_create` (the server chooses the host from launch settings) and
 * ended or acknowledged through the one `update_agent_run` contract.
 */
export interface ChatConversationInput {
  readonly projectId: string;
  readonly moduleId: string;
  readonly provider?: string;
  readonly prompt: string;
}

export interface CreatedChatConversation {
  readonly agentRunId: string;
  readonly agent: string | null;
  readonly host: string;
}

/** The server refused because the chat host is not running. */
export function isChatHostUnavailable(error: unknown): boolean {
  return error instanceof ApiError &&
    (error.body as { code?: unknown } | undefined)?.code === "chat_host_unavailable";
}

async function writeRun<T>(
  write: (execute: WorkTrackerGraphQlExecute) => Promise<T>,
): Promise<T> {
  return studioRuntime().writeWorkTracker({
    graphQl: async (execute) => {
      try {
        return await write(execute);
      } catch (error) {
        return graphQlMutationError(error);
      }
    },
  });
}

export async function createChatConversation(
  input: ChatConversationInput,
): Promise<CreatedChatConversation> {
  const run = await writeRun(async (execute) =>
    (await execute(CreateAgentRunDocument, {
      input: {
        clientRequestId: crypto.randomUUID(),
        projectId: input.projectId,
        moduleId: input.moduleId,
        prompt: input.prompt,
        ...(input.provider ? { provider: input.provider } : {}),
      },
    })).agent_run_create
  );
  await refreshTerminalHoldings();
  return { agentRunId: run.id, agent: run.agent ?? null, host: run.host };
}

/** Ends a chat run: the chat host stops its turn and the row shows it ended. */
export async function endChatConversation(runId: string): Promise<void> {
  await writeRun((execute) => execute(EndChatConversationDocument, { id: runId }));
  await refreshTerminalHoldings();
}

/** Clears the "active outside Ticketry" mark once the chat has been opened. */
export async function acknowledgeChatOutsideActivity(runId: string): Promise<void> {
  await writeRun((execute) =>
    execute(AcknowledgeChatOutsideActivityDocument, { id: runId })
  );
  await refreshTerminalHoldings();
}
