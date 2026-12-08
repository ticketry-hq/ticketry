import type { ChatHostState, ChatHostStatus } from "./contract";

const HOST_STATES: ReadonlySet<string> = new Set<ChatHostState>([
  "off",
  "starting",
  "ready",
  "unreachable",
  "failed",
  "versionMismatch",
]);

function chatHostStatus(state: ChatHostState): ChatHostStatus {
  return Object.freeze({ state, reason: null, found: null, expected: null });
}

/**
 * The two reasons only an attached launch (the person's own T3 Code server)
 * sends with `failed`: T3 Code refused Ticketry's sign-in, or a different T3
 * server answers on the saved address. `reason` is read as any text, so the
 * page accepts these as it accepts the supervisor's.
 */
export const CHAT_HOST_SIGN_IN_EXPIRED = "signInExpired";
export const CHAT_HOST_SERVER_CHANGED = "serverChanged";

export const CHAT_HOST_OFF = chatHostStatus("off");
export const CHAT_HOST_READY = chatHostStatus("ready");
export const CHAT_HOST_STARTING = chatHostStatus("starting");
export const CHAT_HOST_UNKNOWN = chatHostStatus("unknown");

function text(value: unknown): string | null {
  return typeof value === "string" && value.length > 0 ? value : null;
}

/**
 * Narrows one `chat-host-status` payload (`{state, reason, found, expected}`).
 * A state this page does not know is read as Unreachable: the host is there
 * but cannot be used, which is the safest thing to show.
 */
export function parseChatHostStatus(value: unknown): ChatHostStatus {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return chatHostStatus("unreachable");
  }
  const payload = value as Record<string, unknown>;
  const state = typeof payload.state === "string" && HOST_STATES.has(payload.state)
    ? (payload.state as ChatHostState)
    : "unreachable";
  return Object.freeze({
    state,
    reason: state === "failed" ? text(payload.reason) : null,
    found: state === "versionMismatch" ? text(payload.found) : null,
    expected: state === "versionMismatch" ? text(payload.expected) : null,
  });
}
