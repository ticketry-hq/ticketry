import { useEffect, useSyncExternalStore } from "react";
import type { AgentChatEndpoint } from "../../runtime";
import { studioRuntime } from "../../runtime";
import { chatAvailable } from "./chatTabGate";
import { useChatHostStatus } from "./chatHostStatus";

/**
 * The chat endpoint's public view, read once per page through the runtime
 * (desktop: `agent_chat_endpoint`; browser: `GET /agent-chat-dev`). It is not
 * server data and never holds a token, so it lives here rather than in Apollo.
 */
type EndpointLoad =
  | { readonly status: "idle" | "loading" }
  | { readonly status: "ready"; readonly endpoint: AgentChatEndpoint | null };

let load: EndpointLoad = { status: "idle" };
const listeners = new Set<() => void>();

function publish(next: EndpointLoad): void {
  load = next;
  for (const listener of listeners) listener();
}

function requestEndpoint(): void {
  if (load.status !== "idle") return;
  const runtime = studioRuntime().agentChat;
  if (!runtime) {
    publish({ status: "ready", endpoint: null });
    return;
  }
  publish({ status: "loading" });
  runtime.endpoint().then(
    (endpoint) => publish({ status: "ready", endpoint }),
    (error: unknown) => {
      console.warn("[agent-chat] endpoint unavailable", error);
      publish({ status: "ready", endpoint: null });
    },
  );
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

const snapshot = () => load;

/**
 * The endpoint is null unless the chat host is ready, and a host that comes
 * up again may listen on a new origin, so each arrival at ready reads it again.
 */
let lastHostState: string | null = null;

function followHostState(state: string): void {
  const arrived = state === "ready" && lastHostState !== null && lastHostState !== "ready";
  lastHostState = state;
  if (arrived && load.status === "ready") {
    load = { status: "idle" };
    requestEndpoint();
  }
}

/** The endpoint in a build with chat; null until it loads or when absent. */
export function useChatEndpoint(): AgentChatEndpoint | null {
  const available = chatAvailable();
  const hostState = useChatHostStatus().state;
  const current = useSyncExternalStore(subscribe, snapshot, snapshot);
  useEffect(() => {
    if (!available) return;
    requestEndpoint();
    followHostState(hostState);
  }, [available, hostState]);
  return available && current.status === "ready" ? current.endpoint : null;
}

export function threadForRun(
  endpoint: AgentChatEndpoint | null,
  runId: string | null | undefined,
): string | null {
  if (!endpoint || !runId) return null;
  return Object.prototype.hasOwnProperty.call(endpoint.threads, runId)
    ? endpoint.threads[runId]
    : null;
}

/** T3's route for one thread: `<origin>/<environment>/<thread>`. */
export function threadUrl(endpoint: AgentChatEndpoint, threadId: string): string {
  return `${endpoint.origin}/${encodeURIComponent(endpoint.environmentId)}/${encodeURIComponent(threadId)}`;
}

/** Test seam: forget the loaded endpoint. */
export function resetChatEndpointForTests(): void {
  load = { status: "idle" };
  lastHostState = null;
}
