import { useEffect } from "react";
import { studioRuntime, type ChatHostStatus } from "../../runtime";
import {
  CHAT_HOST_OFF,
  CHAT_HOST_STARTING,
  CHAT_HOST_UNKNOWN,
} from "../../runtime/chatHostStatusPayload";
import { createApolloStore } from "../../shared/apollo/localState";
import { chatAvailable } from "./chatTabGate";

interface ChatHostStatusState {
  readonly status: ChatHostStatus;
}

/** The chat host's status, a client-only Apollo row fed by the runtime. */
export const chatHostStatusStore = createApolloStore<ChatHostStatusState>(
  "chat-host-status",
  () => ({ status: CHAT_HOST_UNKNOWN }),
);

let listening = false;

function publish(status: ChatHostStatus): void {
  chatHostStatusStore.setState({ status });
}

/** Starts listening once per page. A build without chat reads Off. */
export function startChatHostStatus(): void {
  if (listening) return;
  listening = true;
  const runtime = chatAvailable() ? studioRuntime().agentChat : undefined;
  if (!runtime) {
    publish(CHAT_HOST_OFF);
    return;
  }
  void runtime.subscribeHostStatus(publish).catch((error: unknown) => {
    console.warn("[agent-chat] chat host status unavailable", error);
  });
}

export function useChatHostStatus(): ChatHostStatus {
  useEffect(startChatHostStatus, []);
  return chatHostStatusStore((state) => state.status);
}

export function currentChatHostStatus(): ChatHostStatus {
  startChatHostStatus();
  return chatHostStatusStore.getState().status;
}

/**
 * Retry: asks the host to come up again. With no supervised host there is
 * nothing to restart, which is what Off means.
 */
export async function retryChatHost(): Promise<void> {
  const runtime = studioRuntime().agentChat;
  const restarted = runtime ? await runtime.restartHost() : false;
  publish(restarted ? CHAT_HOST_STARTING : CHAT_HOST_OFF);
}

/** Test seam: forget the listener and the status. */
export function resetChatHostStatusForTests(): void {
  listening = false;
  publish(CHAT_HOST_UNKNOWN);
}
