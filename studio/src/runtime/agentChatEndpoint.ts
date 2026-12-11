import type {
  AgentChatEndpoint,
  AgentChatStateEvent,
  AgentChatViewState,
} from "./contract";

const VIEW_STATES: ReadonlySet<string> = new Set<AgentChatViewState>([
  "loading",
  "live",
  "returning",
  "signing-in",
  "sign-in-failed",
  "wandered",
  "host-unreachable",
  "thread-archived",
  "thread-missing",
  "remote-version-mismatch",
  "remote-version-mismatch-no-external",
]);

function invalid(reason: string): never {
  throw new Error(`Invalid agent chat endpoint: ${reason}`);
}

/** Validates the public endpoint view returned by either runtime. */
export function parseAgentChatEndpoint(value: unknown): AgentChatEndpoint | null {
  if (value === null || value === undefined) return null;
  if (typeof value !== "object" || Array.isArray(value)) invalid("not an object");
  const { origin, environmentId, threads } = value as Record<string, unknown>;
  if (typeof origin !== "string") invalid("origin must be a string");
  let url: URL;
  try {
    url = new URL(origin);
  } catch {
    return invalid("origin must be an HTTP(S) URL");
  }
  if ((url.protocol !== "http:" && url.protocol !== "https:") || url.origin !== origin.replace(/\/$/, "")) {
    invalid("origin must be a bare HTTP(S) origin");
  }
  if (typeof environmentId !== "string" || environmentId.length === 0) {
    invalid("environmentId must be a non-empty string");
  }
  if (!threads || typeof threads !== "object" || Array.isArray(threads)) {
    invalid("threads must be an object");
  }
  const parsedThreads: Record<string, string> = {};
  for (const [runId, threadId] of Object.entries(threads)) {
    if (typeof threadId !== "string" || threadId.length === 0) {
      invalid("every thread id must be a non-empty string");
    }
    parsedThreads[runId] = threadId;
  }
  return Object.freeze({
    origin: url.origin,
    environmentId,
    threads: Object.freeze(parsedThreads),
  });
}

/** Narrows one `agent-chat-state` payload; anything malformed is dropped. */
export function parseAgentChatStateEvent(value: unknown): AgentChatStateEvent | null {
  if (!value || typeof value !== "object") return null;
  const { runId, selection, state } = value as Record<string, unknown>;
  if (
    typeof runId !== "string" ||
    typeof selection !== "number" ||
    !Number.isSafeInteger(selection) ||
    typeof state !== "string" ||
    !VIEW_STATES.has(state)
  ) {
    return null;
  }
  return { runId, selection, state: state as AgentChatViewState };
}
