import { useEffect } from "react";
import { studioRuntime, type ChatHostStatus } from "../../runtime";
import {
  CHAT_HOST_OFF,
  CHAT_HOST_READY,
  CHAT_HOST_STARTING,
  CHAT_HOST_UNKNOWN,
} from "../../runtime/chatHostStatusPayload";
import { createApolloStore } from "../../shared/apollo/localState";
import { RESTART_REFUSED } from "./chatHostFailure";
import { chatAvailable } from "./chatTabGate";

interface ChatHostStatusState {
  readonly status: ChatHostStatus;
  /**
   * The page has waited `CHAT_HOST_CHECK_TIMEOUT_MS` and the status is still
   * unknown: no `chat-host-status` event and no endpoint. There is no desktop
   * read for the host's status, so the page says it does not know.
   */
  readonly checkTimedOut: boolean;
}

/**
 * How long the page waits to hear from the chat host before it stops saying
 * "Checking" and says the status is unknown.
 */
export const CHAT_HOST_CHECK_TIMEOUT_MS = 5000;

/** The chat host's status, a client-only Apollo row fed by the runtime. */
export const chatHostStatusStore = createApolloStore<ChatHostStatusState>(
  "chat-host-status",
  () => ({ status: CHAT_HOST_UNKNOWN, checkTimedOut: false }),
);

let listening = false;
let checkTimer: ReturnType<typeof setTimeout> | null = null;
/** Counts every status written, so a late Retry answer never overwrites a newer event. */
let revision = 0;

function clearCheckTimer(): void {
  if (checkTimer !== null) clearTimeout(checkTimer);
  checkTimer = null;
}

function startCheckTimer(): void {
  clearCheckTimer();
  checkTimer = setTimeout(() => {
    checkTimer = null;
    if (chatHostStatusStore.getState().status.state === "unknown") {
      chatHostStatusStore.setState({ checkTimedOut: true });
    }
  }, CHAT_HOST_CHECK_TIMEOUT_MS);
}

/**
 * Any known status overrides "unknown" at once. Another "unknown" (the
 * desktop's first endpoint read found nothing) leaves the wait running.
 */
function publish(status: ChatHostStatus): void {
  revision += 1;
  if (status.state === "unknown") {
    chatHostStatusStore.setState({ status });
    return;
  }
  clearCheckTimer();
  chatHostStatusStore.setState({ status, checkTimedOut: false });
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
  if (chatHostStatusStore.getState().status.state === "unknown") startCheckTimer();
  void runtime.subscribeHostStatus(publish).catch((error: unknown) => {
    console.warn("[agent-chat] chat host status unavailable", error);
  });
}

export function useChatHostStatus(): ChatHostStatus {
  useEffect(startChatHostStatus, []);
  return chatHostStatusStore((state) => state.status);
}

export function useChatHostCheckTimedOut(): boolean {
  useEffect(startChatHostStatus, []);
  return chatHostStatusStore((state) => state.checkTimedOut);
}

export function currentChatHostStatus(): ChatHostStatus {
  startChatHostStatus();
  return chatHostStatusStore.getState().status;
}

/**
 * "Check again" for an unknown status: shows Checking at once and reads the
 * endpoint again, which the desktop serves only while the host is Ready. It
 * never restarts the host. Still nothing after the wait reads unknown again.
 */
export async function checkChatHostAgain(): Promise<void> {
  const runtime = chatAvailable() ? studioRuntime().agentChat : undefined;
  if (!runtime || chatHostStatusStore.getState().status.state !== "unknown") return;
  chatHostStatusStore.setState({ checkTimedOut: false });
  startCheckTimer();
  let endpoint: unknown = null;
  try {
    endpoint = await runtime.endpoint();
  } catch (error) {
    console.warn("[agent-chat] chat host check failed", error);
  }
  if (endpoint && chatHostStatusStore.getState().status.state === "unknown") {
    publish(CHAT_HOST_READY);
  }
}

/**
 * Retry: asks the host to come up again, showing Starting at once. With no
 * supervised host (or no chat in this desktop build) there is nothing to
 * restart, which is what Off means; any other refusal reads as a failed
 * restart with a next step. A status event that arrives meanwhile wins.
 */
export async function retryChatHost(): Promise<void> {
  const runtime = studioRuntime().agentChat;
  if (!runtime) {
    publish(CHAT_HOST_OFF);
    return;
  }
  publish(CHAT_HOST_STARTING);
  const started = revision;
  let outcome: ChatHostStatus | null;
  try {
    outcome = (await runtime.restartHost()) ? null : CHAT_HOST_OFF;
  } catch (error) {
    console.warn("[agent-chat] chat host restart refused", error);
    outcome = Object.freeze({
      state: "failed",
      reason: RESTART_REFUSED,
      found: null,
      expected: null,
    });
  }
  if (outcome && revision === started) publish(outcome);
}

/** Test seam: forget the listener, the wait and the status. */
export function resetChatHostStatusForTests(): void {
  listening = false;
  clearCheckTimer();
  publish(CHAT_HOST_UNKNOWN);
  chatHostStatusStore.setState({ checkTimedOut: false });
}
