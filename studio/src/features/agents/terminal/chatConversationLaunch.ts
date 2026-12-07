import { TEMP_TASK_ID } from "../types";
import { useClientStore } from "../../../state/clientStore";
import { rememberStudioWorkspaceTarget } from "../../workspace-state/studioWorkspaceTarget";
import { scratchBucketId } from "./internal/sessionStore";
import {
  createChatConversation,
  isChatHostUnavailable,
  type ChatConversationInput,
} from "./internal/chatConversationTransport";

export type RunHost = "terminal" | "t3_thread";

/** Why a chat did not start, and whether a terminal Conversation can stand in. */
export interface ChatLaunchRefusal {
  readonly message: string;
  readonly offerTerminal: boolean;
}

export type ChatLaunchResult =
  | { readonly kind: "launched"; readonly agentRunId: string }
  | { readonly kind: "refused"; readonly refusal: ChatLaunchRefusal };

const HOST_NOT_RUNNING: ChatLaunchRefusal = {
  message: "Chat host is not running",
  offerTerminal: true,
};

/**
 * Which host a new Conversation runs on: the composer's choice, else the
 * saved default host, else a terminal. A build without chat always runs in a
 * terminal and ignores both. Nothing here falls back from Chat to a
 * terminal: a Chat that cannot start is refused, visibly.
 */
export function resolveRunHost(
  choice: RunHost | null | undefined,
  defaultHost: RunHost | null | undefined,
  chatOffered: boolean,
): RunHost {
  if (!chatOffered) return "terminal";
  return choice ?? defaultHost ?? "terminal";
}

/**
 * Starts one chat Conversation and selects its chat tab. With the host not
 * Ready it refuses before writing anything, and a server refusal for the
 * same reason reads the same way, so the caller can offer a terminal instead.
 */
export async function launchChatConversation(
  input: ChatConversationInput,
  hostReady: boolean,
): Promise<ChatLaunchResult> {
  if (!hostReady) return { kind: "refused", refusal: HOST_NOT_RUNNING };
  let created;
  try {
    created = await createChatConversation(input);
  } catch (error) {
    if (isChatHostUnavailable(error)) {
      return { kind: "refused", refusal: HOST_NOT_RUNNING };
    }
    throw error;
  }
  const bucket = scratchBucketId(input.moduleId);
  const workspace = useClientStore.getState();
  workspace.selectTask(TEMP_TASK_ID);
  workspace.selectChatRun(bucket, created.agentRunId);
  rememberStudioWorkspaceTarget(bucket, { kind: "chat", agentRunId: created.agentRunId });
  return { kind: "launched", agentRunId: created.agentRunId };
}
