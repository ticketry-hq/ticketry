import { TEMP_TASK_ID } from "../types";
import { useClientStore } from "../../../state/clientStore";
import { rememberStudioWorkspaceTarget } from "../../workspace-state/studioWorkspaceTarget";
import { scratchBucketId } from "./internal/sessionStore";
import {
  chatErrorCode,
  createChatConversation,
  isChatHostUnavailable,
  type ChatConversationInput,
} from "./internal/chatConversationTransport";
import { apiErrorMessage } from "../../../shared/api/errors";

export type RunHost = "terminal" | "t3_thread";

/** Why a chat did not start, and whether a terminal Conversation can stand in. */
export interface ChatLaunchRefusal {
  readonly message: string;
  readonly offerTerminal: boolean;
}

/**
 * `unconfirmed`: the start failed at a point where the chat may already
 * exist, so offering a terminal on the same prompt could make two agents.
 */
export type ChatLaunchResult =
  | { readonly kind: "launched"; readonly agentRunId: string }
  | { readonly kind: "refused"; readonly refusal: ChatLaunchRefusal }
  | { readonly kind: "unconfirmed"; readonly message: string };

/** What a refusal for a host that is not running says, unless the caller words it. */
const HOST_NOT_RUNNING = "Chat host is not running";

/**
 * Server codes raised before anything is written: the host check, request
 * validation and preparation (one transaction), and T3's refusal, which
 * settles the run as failed before it returns. Every other failure, including
 * `chat_launch_failed` and transport errors, may come after the run exists.
 */
const REFUSED_BEFORE_WRITE = new Set([
  "chat_host_unavailable",
  "chat_launch_rejected",
  "invalid_input",
  "terminal_launch_unavailable",
  "terminal_launch_invalid",
  "module_folder_unusable",
  "chat_provider_unsupported",
  "chat_profile_unsupported",
]);

/** Whether a failed chat start is known to have written nothing. */
export function chatStartRefusedBeforeWrite(error: unknown): boolean {
  const code = chatErrorCode(error);
  return code !== null && REFUSED_BEFORE_WRITE.has(code);
}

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
 * A failure that may have come after the run was written is `unconfirmed`.
 * `notRunning` words that refusal: the caller knows whether this launch is
 * attached to the person's T3 Code or waits for a restart to switch servers.
 */
export async function launchChatConversation(
  input: ChatConversationInput,
  hostReady: boolean,
  notRunning: string = HOST_NOT_RUNNING,
): Promise<ChatLaunchResult> {
  const notRunningRefusal: ChatLaunchRefusal = { message: notRunning, offerTerminal: true };
  if (!hostReady) return { kind: "refused", refusal: notRunningRefusal };
  let created;
  try {
    created = await createChatConversation(input);
  } catch (error) {
    if (isChatHostUnavailable(error)) {
      return { kind: "refused", refusal: notRunningRefusal };
    }
    if (chatStartRefusedBeforeWrite(error)) {
      return {
        kind: "refused",
        refusal: { message: apiErrorMessage(error), offerTerminal: true },
      };
    }
    // The server's own sentence (its `detail`), never a bare error code.
    return { kind: "unconfirmed", message: apiErrorMessage(error) };
  }
  const bucket = scratchBucketId(input.moduleId);
  const workspace = useClientStore.getState();
  workspace.selectTask(TEMP_TASK_ID);
  workspace.selectChatRun(bucket, created.agentRunId);
  rememberStudioWorkspaceTarget(bucket, { kind: "chat", agentRunId: created.agentRunId });
  return { kind: "launched", agentRunId: created.agentRunId };
}
