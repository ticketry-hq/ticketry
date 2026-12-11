import { studioRuntime } from "../../../../runtime";
import type { WorkTrackerGraphQlExecute } from "../../../../runtime/contract";
import { graphQlMutationError } from "../../../../shared/api/graphqlError";
import { ApiError } from "../../../../shared/api/errors";
import { refreshTerminalHoldings } from "../refresh";
import { writeEndedRunToTickets } from "../endedRunTickets";
import { CreateAgentRunDocument } from "../generated/agentRunCreate.documents";
import { AcknowledgeChatOutsideActivityDocument } from "../generated/acknowledgeOutsideActivity.documents";
import { CloseChatConversationDocument } from "../generated/closeChatConversation.documents";
import { EndChatConversationDocument } from "../generated/endChatConversation.documents";
import { applyAgentRunState, writeAgentRunHostFacts } from "../../status/apolloHolding";

/**
 * Chat conversations are Agent Runs on the chat host. They are created by
 * `agent_run_create` (the server chooses the host from launch settings) and
 * ended or acknowledged through the one `update_agent_run` contract.
 */
export interface ChatConversationInput {
  readonly projectId: string;
  readonly moduleId: string;
  readonly provider?: string;
  readonly chatEnvironmentId?: string;
  readonly prompt: string;
}

export interface CreatedChatConversation {
  readonly agentRunId: string;
  readonly agent: string | null;
  readonly host: string;
}

/** The server's error code for a refused chat write, if it gave one. */
export function chatErrorCode(error: unknown): string | null {
  if (!(error instanceof ApiError)) return null;
  const code = (error.body as { code?: unknown } | undefined)?.code;
  return typeof code === "string" ? code : null;
}

/** The server refused because the chat host is not running. */
export function isChatHostUnavailable(error: unknown): boolean {
  return chatErrorCode(error) === "chat_host_unavailable";
}

/**
 * Refreshes the lists after a committed write. The write already happened,
 * so a failed refresh is logged and never reported as a failed write.
 */
async function refreshAfterWrite(): Promise<void> {
  try {
    await refreshTerminalHoldings();
  } catch (error) {
    console.warn("[agent-chat] lists not refreshed after a chat write", error);
  }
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
        ...(input.chatEnvironmentId ? { chatEnvironmentId: input.chatEnvironmentId } : {}),
      },
    })).agent_run_create
  );
  await refreshAfterWrite();
  return { agentRunId: run.id, agent: run.agent ?? null, host: run.host };
}

/**
 * Ends a chat run: the chat host stops its turn and the row shows it ended.
 * Throws only when the end itself fails; the returned run marks the row
 * ended at once, whatever the refresh after it does.
 */
export async function endChatConversation(runId: string): Promise<void> {
  const ended = await writeRun(async (execute) =>
    (await execute(EndChatConversationDocument, { id: runId })).update_agent_run
  );
  // The holding uses lifecycle states: the server's terminated outcome maps
  // to exited. The Conversations row below retains its exact status/end_kind.
  // Use the caller's holding key, as the GraphQL codec can normalize IDs.
  if (ended.endedAt) applyAgentRunState(runId, "exited", ended.endedAt);
  writeEndedRunToTickets(ended);
  await refreshAfterWrite();
}

/**
 * Closes a chat run: ends it when it is still live and puts it away, so it
 * leaves the Conversations rows and the ticket's Chat tab. Throws only when
 * the close itself is refused; the returned run removes the row and the tab
 * at once, whatever the refresh after it does.
 */
export async function closeChatConversation(runId: string): Promise<void> {
  const closed = await writeRun(async (execute) =>
    (await execute(CloseChatConversationDocument, { id: runId })).update_agent_run
  );
  writeEndedRunToTickets(closed);
  writeAgentRunHostFacts(runId, { closed_at: closed.closedAt ?? null });
  await refreshAfterWrite();
}

/** Clears the "active outside Ticketry" mark once the chat has been opened. */
export async function acknowledgeChatOutsideActivity(runId: string): Promise<void> {
  await writeRun((execute) =>
    execute(AcknowledgeChatOutsideActivityDocument, { id: runId })
  );
  await refreshTerminalHoldings();
}
