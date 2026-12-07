import { useEffect, useSyncExternalStore } from "react";
import type { AgentChatEndpoint } from "../../runtime";
import { studioRuntime } from "../../runtime";
import { isChatTabGateOpen } from "./chatTabGate";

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

/** The endpoint while the gate is open; null until it loads or when absent. */
export function useChatEndpoint(): AgentChatEndpoint | null {
  const gateOpen = isChatTabGateOpen();
  const current = useSyncExternalStore(subscribe, snapshot, snapshot);
  useEffect(() => {
    if (gateOpen) requestEndpoint();
  }, [gateOpen]);
  return gateOpen && current.status === "ready" ? current.endpoint : null;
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
}
